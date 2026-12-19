//! 知识卡片操作（创建/裁定/跳转）与快照锁定/撤销、来源创建。

use serde_json::json;

use crate::ui::*;

impl ApiaristView {
    pub(crate) fn select_kn_snapshot(&mut self, snapshot_id: String, cx: &mut Context<Self>) {
        self.reader.detail += 1;
        let ticket = self.reader.detail;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "knowledge/snapshot/get",
                    json!({ "snapshotId": snapshot_id }),
                )
                .await;
            this.update(cx, |this, cx| {
                if this.reader.detail != ticket {
                    return;
                }
                if let Ok(v) = r {
                    this.kn_selected_snapshot = v["snapshot"]["id"].as_str().map(str::to_string);
                    this.kn_detail = Some(v);
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 知识页「新建知识卡」：挂在当前选中快照下，初始状态 draft。
    pub(crate) fn create_kn_card(&mut self, cx: &mut Context<Self>) {
        let snapshot_id = self.kn_selected_snapshot.clone().unwrap_or_default();
        if snapshot_id.is_empty() {
            self.status = "请先在快照列表选择一个快照".to_string();
            cx.notify();
            return;
        }
        let title = self.kn_new_card_title.read(cx).value().trim().to_string();
        if title.is_empty() {
            self.status = "请填写知识卡标题".to_string();
            cx.notify();
            return;
        }
        let body = self.kn_new_card_body.read(cx).value().to_string();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "knowledge/card/create",
                    json!({
                        "snapshotId": snapshot_id,
                        "title": title,
                        "body": body,
                        "status": "draft",
                    }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.kn_new_card_open = false;
                    this.status = "已新建知识卡（draft，需裁定）".to_string();
                    this.refresh_knowledge(cx);
                }
                Err(e) => {
                    this.status = format!("新建知识卡失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 锁定派生 / 重新派生。
    pub(crate) fn kn_lock(&mut self, regenerate: bool, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let spec = self.kn_selected_spec.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "knowledge/snapshot/lock",
                    json!({ "specId": spec, "regenerate": regenerate }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    this.status = format!(
                        "已{} seq {}",
                        if regenerate {
                            "重新派生"
                        } else {
                            "锁定派生"
                        },
                        v["snapshot"]["seq"].as_i64().unwrap_or(0)
                    );
                    this.refresh_knowledge(cx);
                }
                Err(e) => {
                    this.status = format!("派生失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn kn_revoke(&mut self, snapshot_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "knowledge/snapshot/revoke",
                    json!({ "snapshotId": snapshot_id }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.status = "已撤销锁定（历史保留）".into();
                    this.refresh_knowledge(cx);
                }
                Err(e) => {
                    this.status = format!("撤销失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 深链跳转：选中快照并高亮对应知识卡。
    pub(crate) fn kn_jump_card(
        &mut self,
        snapshot_id: String,
        card_id: String,
        link: String,
        seq: i64,
        cx: &mut Context<Self>,
    ) {
        self.kn_focus_card = Some(card_id);
        self.status = format!("已定位 seq {seq} · {link}");
        self.select_kn_snapshot(snapshot_id, cx);
    }

    /// 裁定未决知识卡（finalized 为吸收态；失败保持原状）。
    pub(crate) fn kn_decide_card(
        &mut self,
        card_id: String,
        status: &'static str,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "knowledge/card/decide",
                    json!({ "cardId": card_id, "status": status }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    this.status = format!(
                        "已裁定知识卡 → {}",
                        v["card"]["status"].as_str().unwrap_or("")
                    );
                    this.refresh_knowledge(cx);
                }
                Err(e) => {
                    this.status = format!("裁定失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 知识页「新建源文档」：knowledge/source/create（项目归属由内核按需求推导）。
    pub(crate) fn create_kn_source(&mut self, cx: &mut Context<Self>) {
        let spec_id = self.kn_selected_spec.clone();
        if spec_id.is_empty() {
            self.status = "请先在 Spec 页签选择一个需求".to_string();
            cx.notify();
            return;
        }
        let name = self.kn_new_src_name.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.status = "请填写源文档名称".to_string();
            cx.notify();
            return;
        }
        let body = self.kn_new_src_body.read(cx).value().to_string();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "knowledge/source/create",
                    json!({ "specId": spec_id, "name": name, "body": body }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    let label = v["source"]["name"].as_str().unwrap_or("").to_string();
                    this.kn_new_src_open = false;
                    this.status = format!("已新建源文档 {label}");
                    this.refresh_knowledge(cx);
                }
                Err(e) => {
                    this.status = format!("新建源文档失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 打开源文档编辑器：内容只放进编辑器，保存时再走写意图。
    pub(crate) fn kn_start_edit(
        &mut self,
        source_id: String,
        body: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.kn_edit_source = Some(source_id);
        let state = self.kn_edit_state.clone();
        cx.update_entity(&state, |state, state_cx| {
            state.set_value(body, window, state_cx);
        });
        cx.notify();
    }
}
