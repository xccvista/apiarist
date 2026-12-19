//! 事件补拉（events/since）与需求追加（chain/requirement/add）。

use serde_json::{json, Value};

use crate::event_recovery::{apply_batch, CLIENT_ID};
use crate::ui::*;

use super::session_phase::phase_for_session;

impl ApiaristView {
    /// 按本地游标拉取领域事件并增量刷新；批准事件由内核标记为不可重放，
    /// 即使响应里意外出现也会被 [`event_recovery::apply_batch`] 过滤。
    pub(crate) fn catch_up_events(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let start = self.event_cursor.max(0);
        cx.spawn(async move |this, cx| {
            let mut cursor = start;
            for page in 0..EVENT_MAX_PAGES {
                let r = client
                    .call(
                        "events/since",
                        json!({
                            "after": cursor,
                            "clientId": CLIENT_ID,
                            "limit": EVENT_PAGE_LIMIT,
                        }),
                    )
                    .await;
                let v = match r {
                    Ok(v) => v,
                    Err(e) => {
                        this.update(cx, |this, cx| {
                            this.status = format!("事件恢复失败：{e}");
                            cx.notify();
                        })
                        .ok();
                        break;
                    }
                };
                let events = v
                    .get("events")
                    .and_then(|x| x.as_array())
                    .cloned()
                    .unwrap_or_default();
                let batch_len = events.len();
                let response_cursor = v.get("cursor").and_then(|x| x.as_i64()).unwrap_or(cursor);
                let max_seq = v.get("maxSeq").and_then(|x| x.as_i64());
                let outcome = apply_batch(&events, response_cursor, cursor, max_seq);
                let reset_required = outcome.reset_required;
                let next_cursor = outcome.cursor.max(0);
                let areas = outcome.areas;
                let skipped = outcome.skipped;
                let done = batch_len < EVENT_PAGE_LIMIT as usize;
                let updated = this.update(cx, |this, cx| {
                    if reset_required {
                        this.event_cursor = 0;
                        this.refresh_all_snapshots(cx);
                        this.status = "内核数据已重置，已重新加载快照".into();
                        this.persist_view_state();
                        cx.notify();
                        return;
                    }
                    this.event_cursor = next_cursor;
                    if !areas.is_empty() {
                        this.apply_recovery_areas(&areas, cx);
                    }
                    if batch_len > 0 {
                        this.status = if skipped > 0 {
                            format!("已恢复 {batch_len} 条变更（忽略 {skipped} 条）")
                        } else {
                            format!("已恢复 {batch_len} 条变更")
                        };
                    }
                    this.persist_view_state();
                    cx.notify();
                });
                if updated.is_err() || reset_required || done {
                    if !done && !reset_required {
                        this.update(cx, |this, cx| {
                            this.status = format!("事件较多，已恢复前 {} 页", page + 1);
                            cx.notify();
                        })
                        .ok();
                    }
                    break;
                }
                cursor = next_cursor;
            }
        })
        .detach();
    }

    /// 需求链路「新增条目」：chain/requirement/add（写审计）。
    pub(crate) fn add_requirement(&mut self, cx: &mut Context<Self>) {
        let spec_id = self.kn_selected_spec.clone();
        if spec_id.is_empty() {
            self.status = "请先选择一个需求".to_string();
            cx.notify();
            return;
        }
        let key = self.ind_req_key.read(cx).value().trim().to_string();
        let title = self.ind_req_title.read(cx).value().trim().to_string();
        let acceptance = self.ind_req_acceptance.read(cx).value().trim().to_string();
        if key.is_empty() || title.is_empty() {
            self.status = "key 与标题都必填".to_string();
            cx.notify();
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let mut params = json!({
                "specId": spec_id,
                "key": key,
                "title": title,
            });
            if !acceptance.is_empty() {
                params["acceptance"] = json!(acceptance);
            }
            let r = client.call("chain/requirement/add", params).await;
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    let k = v["requirement"]["key"].as_str().unwrap_or("").to_string();
                    this.ind_req_open = false;
                    this.status = format!("已新增需求条目 {k}");
                    this.load_ind_chain(cx);
                }
                Err(e) => {
                    this.status = format!("新增需求条目失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 切换项目后刷新全部区域：会话、收件箱（含 pending 计数）、项目，以及当前视图数据。
    ///
    /// B4：编排页也要跟着换——它有自己的 project 选择器与 scope/task 快照，
    /// 漏了这一步就会出现「标题栏是 B 项目、编排页还是 A 项目的 scope」。
    pub(crate) fn refresh_all_areas(&mut self, cx: &mut Context<Self>) {
        self.refresh_sessions(false, cx);
        self.refresh_inbox(cx);
        self.refresh_projects(cx);
        match self.view {
            shell::View::Assets => self.refresh_assets(cx),
            shell::View::Industry if self.ind_tab == "chain" => self.refresh_knowledge(cx),
            shell::View::Knowledge => self.refresh_knowledge(cx),
            shell::View::Orchestration => self.refresh_orchestration(cx),
            _ => {}
        }
    }

    /// 资产详情区的只读预览块：文本资产显示净化后的正文；否则显示元数据 +「不支持预览」。
    /// 只读预览；正文编辑走详情区的「编辑正文」（`asset/update`）。
    pub(crate) fn render_asset_preview(
        &self,
        asset: &Value,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = asset
            .get("name")
            .or_else(|| asset.get("title"))
            .and_then(|v| v.as_str())
            .unwrap_or("（未命名资产）")
            .to_string();
        let kind = asset
            .get("kind")
            .and_then(|v| v.as_str())
            .unwrap_or("—")
            .to_string();
        let size = asset
            .get("size")
            .map(|v| v.to_string())
            .unwrap_or_else(|| "—".into());
        let path = asset
            .get("path")
            .and_then(|v| v.as_str())
            .unwrap_or("—")
            .to_string();
        let mut body: Vec<AnyElement> = vec![
            div().text_sm().text_color(rgb(TEXT)).child(name).into_any(),
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(format!("kind: {kind}    size: {size}"))
                .into_any(),
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(format!("path: {path}"))
                .into_any(),
        ];
        match Self::asset_preview_text(asset) {
            Some(text) => {
                body.push(
                    div()
                        .mt_2()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(BORDER))
                        .bg(rgb(PANEL))
                        .text_xs()
                        .text_color(rgb(TEXT))
                        .child(text)
                        .into_any(),
                );
            }
            None => {
                body.push(
                    div()
                        .mt_2()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child("不支持预览")
                        .into_any(),
                );
            }
        }
        body.push(
            div()
                .mt_2()
                .text_xs()
                .text_color(rgb(MUTED))
                .child("编辑：在右侧详情区用「编辑正文」")
                .into_any(),
        );
        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .children(body)
            .into_any()
    }

    /// 会话阶段：授权请求优先于生成中（用户先要做一个决定），其余为空闲。
    ///
    /// 与原型一致，阶段按会话自身归属：切走之后原会话仍可显示「待确认 / 进行中」，
    /// 不再只看当前选中项。分组、徽标、筛选共用这一处口径。
    pub(crate) fn phase_for(&self, s: &SessionItem) -> SessionPhase {
        phase_for_session(&s.id, &self.run_sessions, &self.permissions)
    }
}
