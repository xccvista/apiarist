//! 结束会话弹窗：冷归档确认 + scratch 资产清单说明。
//!
//! 原型（`apiarist-ui-prototype.html:5242-5245`）要求结束会话前先弹确认框，列清
//! scratch 数量、artifact 保留与资产清单生成规则。此前视图把列表 `×` 和头部
//! 按钮都接到 `session/delete`（硬删、无确认），本模块改回原型口径：
//! **只走 `session/close` 冷归档**，硬删不再从会话页暴露。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::{json, Value};

use crate::ui::*;

impl ApiaristView {
    /// 只统计状态为 scratch 的资产；未知状态不计入，避免高估归档数量。
    pub(crate) fn scratch_count(assets: &[Value]) -> usize {
        assets
            .iter()
            .filter(|a| a.get("state").and_then(Value::as_str) == Some("scratch"))
            .count()
    }

    /// 打开「结束会话」确认弹窗，并异步拉取该会话的 scratch 数量。
    pub(crate) fn open_end_session_modal(&mut self, id: String, cx: &mut Context<Self>) {
        let project_id = self
            .sessions
            .iter()
            .find(|s| s.id == id)
            .and_then(|s| s.project_id.clone())
            .unwrap_or_else(|| self.active_project.clone());
        self.confirm_end = Some(id.clone());
        self.end_scratch_count = None;
        self.modal = Some(ModalKind::EndSession);
        self.status = "结束会话为冷归档，历史消息与成果资产均保留".into();

        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "asset/list",
                    json!({
                        "projectId": project_id,
                        "sessionId": id,
                        "state": "scratch",
                    }),
                )
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        let assets = v
                            .get("assets")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                        this.end_scratch_count = Some(Self::scratch_count(&assets));
                    }
                    Err(e) => {
                        // 统计失败不能挡住归档：弹窗显示「未知」，内核仍会如实归档。
                        this.status = format!("资产清单统计失败：{e}（不影响结束会话）");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    /// 确认结束：调用 `session/close` 冷归档（可恢复），不清空消息历史。
    pub(crate) fn submit_end_session(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.confirm_end.clone() else {
            self.close_modal(cx);
            return;
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("session/close", json!({ "sessionId": id.clone() }))
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        let archived = v.get("archivedAssets").and_then(Value::as_i64).unwrap_or(0);
                        let warning = v
                            .get("assetsWarning")
                            .and_then(Value::as_str)
                            .unwrap_or("")
                            .to_string();
                        this.run_sessions.remove(&id);
                        // 已归档会话的后台流式预览不再有机会回填，直接丢弃（#124）。
                        this.bg_streams.remove(&id);
                        if this.selected.as_deref() == Some(id.as_str()) {
                            this.selected = None;
                            this.busy = false;
                            this.clear_composer_on_active_window(cx);
                            this.messages.clear();
                            this.streaming = None;
                            this.streaming_reasoning = None;
                            this.gen_start = None;
                        }
                        this.confirm_end = None;
                        this.end_scratch_count = None;
                        this.modal = None;
                        this.status = if warning.is_empty() {
                            format!("已结束会话（冷归档，可恢复）· {archived} 项 scratch 已归档")
                        } else {
                            format!("已结束会话，资产归档告警：{warning}")
                        };
                        this.refresh_sessions(false, cx);
                    }
                    Err(e) => this.status = format!("结束会话失败：{e}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 「结束会话 · <名称>」确认弹窗正文。
    pub(crate) fn render_end_session_modal(&self, view: &Entity<Self>) -> AnyElement {
        let name = self
            .confirm_end
            .as_deref()
            .and_then(|id| self.sessions.iter().find(|s| s.id == id))
            .map(|s| s.name.clone())
            .unwrap_or_else(|| "（未命名会话）".to_string());
        let scratch = match self.end_scratch_count {
            Some(n) => format!("{n} 项"),
            None => "统计中".to_string(),
        };
        let cancel_view = view.clone();
        let confirm_view = view.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .text_sm()
                    .text_color(rgb(TEXT))
                    .child(format!("结束会话 · {name}")),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("按 ADR 0004 §4.1，结束会话不做删 / 留判定："),
            )
            .child(div().text_xs().text_color(rgb(MUTED)).child(format!(
                "· {scratch} scratch 临时资产全部转入冷归档（默认保留，完全可逆）"
            )))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("· 成果 artifact 保留在资产库，免淘汰"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("· 同步生成资产清单，供检索与恢复"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(WARN))
                    .child("此操作不删除会话；历史消息保留，可从归档恢复。"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("end-session-cancel")
                            .debug_selector(|| "end-session-cancel".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &cancel_view, |this, cx| {
                                    this.close_modal(cx);
                                });
                            })
                            .child("取消"),
                    )
                    .child(
                        div()
                            .id("end-session-confirm")
                            .debug_selector(|| "end-session-confirm".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(ACCENT))
                            .text_xs()
                            .text_color(rgb(PANEL))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &confirm_view, |this, cx| {
                                    this.submit_end_session(cx);
                                });
                            })
                            .child("结束并冷归档"),
                    ),
            )
            .into_any()
    }
}

#[cfg(test)]
mod tests {
    // 显式导入，避免父模块的 `crate::ui::*` 把同名 `test` 宏带进 `#[test]` 解析。
    use super::ApiaristView;
    use serde_json::json;

    #[test]
    fn scratch_count_only_counts_scratch_assets() {
        let assets = vec![
            json!({ "state": "scratch" }),
            json!({ "state": "artifact" }),
            json!({ "state": "archived" }),
            json!({ "state": "scratch" }),
            json!({}),
        ];
        assert_eq!(ApiaristView::scratch_count(&assets), 2);
        assert_eq!(ApiaristView::scratch_count(&[]), 0);
    }
}
