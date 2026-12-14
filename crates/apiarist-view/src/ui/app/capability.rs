//! 动作方法：capability（第 1/1 片）。

use serde_json::{json, Value};

use crate::ui::*;

impl ApiaristView {
    pub(crate) fn refresh_capabilities(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let contrib_client = client.clone();
        let filter = self.cap_filter.clone();
        cx.spawn(async move |this, cx| {
            let mut params = json!({ "includeDisabled": true });
            if filter != "all" {
                params["kind"] = json!(filter);
            }
            let r = client.call("capability/list", params).await;
            // 运行时装配：只含已启用能力；启停后每次刷新即时反映（FR-CAP-03）。
            let contrib = contrib_client
                .call("capability/contributions", json!({}))
                .await;
            this.update(cx, |this, cx| {
                if let Ok(v) = r {
                    this.caps = v["capabilities"].as_array().cloned().unwrap_or_default();
                }
                if let Ok(v) = contrib {
                    this.cap_contributions = v;
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn set_cap_filter(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        self.cap_filter = kind.to_string();
        self.refresh_capabilities(cx);
    }

    /// 第一次打开详情只读发现字段；点「激活」才读取完整 manifest（渐进加载）。
    pub(crate) fn select_capability(
        &mut self,
        kind: String,
        id: String,
        activate: bool,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let key = (kind.clone(), id.clone());
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "capability/get",
                    json!({ "kind": kind, "id": id, "activate": activate }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    this.cap_selected = Some(key);
                    this.cap_detail = Some(v);
                    if activate {
                        this.status = "已激活并读取完整 manifest".into();
                    }
                    this.refresh_capabilities(cx);
                }
                Err(e) => {
                    this.status = format!("读取能力失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn cap_toggle(
        &mut self,
        kind: String,
        id: String,
        enabled: bool,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "capability/enable",
                    json!({ "kind": kind, "id": id, "enabled": enabled }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.status = format!("能力已{}", if enabled { "启用" } else { "停用" });
                    this.cap_detail = None;
                    this.refresh_capabilities(cx);
                }
                Err(e) => {
                    this.status = format!("能力启停失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // -- 定时与设置（需求 §10.8 / §13） -------------------------------------

    /// 能力中心：插件 / Skill 卡片、启停与渐进加载详情（需求 §12）。
    /// 展开 manifest 编辑器：只把当前 manifest 放进编辑器，保存时才走写意图。
    pub(crate) fn cap_start_edit(
        &mut self,
        manifest: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = self.cap_manifest_state.clone();
        cx.update_entity(&state, |s, scx| {
            s.set_value(manifest, window, scx);
        });
        self.cap_manifest_open = true;
        cx.notify();
    }

    /// 保存 manifest：解析 JSON 后重发 capability/register，并重新读取详情。
    pub(crate) fn cap_save_manifest(&mut self, cx: &mut Context<Self>) {
        let text = self.cap_manifest_state.read(cx).value().to_string();
        let manifest: Value = match serde_json::from_str(&text) {
            Ok(v) => v,
            Err(e) => {
                self.status = format!("manifest JSON 解析失败：{e}");
                cx.notify();
                return;
            }
        };
        let (kind, id) = self.cap_selected.clone().unwrap_or_default();
        let d = self.cap_detail.clone().unwrap_or(Value::Null);
        let cap = d["capability"].clone();
        let mut params = json!({
            "kind": kind,
            "id": id,
            "name": cap["name"].as_str().unwrap_or(&id),
            "scope": cap["scope"].as_str().unwrap_or("user"),
            "path": cap["path"].as_str().unwrap_or(""),
            "manifest": manifest,
            "triggers": cap["triggers"].clone(),
            "source": cap["source"].as_str().unwrap_or("local"),
        });
        if let Some(v) = cap["version"].as_str() {
            params["version"] = json!(v);
        }
        if let Some(v) = cap["description"].as_str() {
            params["description"] = json!(v);
        }
        if let Some(v) = cap["project_id"].as_str() {
            params["projectId"] = json!(v);
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client.call("capability/update", params).await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.status = "manifest 已更新（写意图）".into();
                    this.cap_manifest_open = false;
                    this.select_capability(kind.clone(), id.clone(), true, cx);
                }
                Err(e) => {
                    this.status = format!("manifest 保存失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}
