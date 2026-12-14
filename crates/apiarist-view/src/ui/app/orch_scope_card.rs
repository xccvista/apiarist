//! 编排 scope 卡片的增量部件：来源徽标与删除二次确认条。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::Value;

use crate::ui::*;

use super::orch_labels::scope_source_label;

/// 来源徽标：回答「这个编排是谁开起来的」（手动 / 会话派发 / 定时）。
/// 挂在卡片标题行，只读、不可点。
pub(crate) fn orch_source_badge(s: &Value) -> AnyElement {
    let sid = s["id"].as_str().unwrap_or("").to_string();
    let label = scope_source_label(s["source"].as_str().unwrap_or(""));
    div()
        .id(format!("scope-source-{sid}"))
        .debug_selector(move || format!("scope-source-{sid}"))
        .px_2()
        .py_1()
        .rounded_md()
        .bg(rgb(PANEL))
        .text_xs()
        .text_color(rgb(MUTED))
        .child(SharedString::from(format!("来源 {label}")))
        .into_any()
}

/// 分段进度条：每个子任务一格，按终态着色（verified 绿 / failed·skipped·cancelled 红 /
/// 未终态灰）。只读、不可点。内核 scope 对象不带逐任务状态，这里由视图从
/// `orch_tasks` 按 `scopeId` 聚合（不引入新 RPC 字段）。
pub(crate) fn orch_scope_progress(all_tasks: &[Value], scope_id: &str) -> AnyElement {
    let mut segs: Vec<AnyElement> = Vec::new();
    for t in all_tasks
        .iter()
        .filter(|t| t["scopeId"].as_str() == Some(scope_id))
    {
        let status = t["status"].as_str().unwrap_or("");
        let verdict = t["verdict"].as_str().unwrap_or("");
        let color = if status == "verified" || verdict == "verified" || verdict == "pass" {
            OK
        } else if matches!(status, "failed" | "cancelled" | "canceled" | "skipped")
            || verdict == "failed"
            || verdict == "fail"
        {
            DANGER
        } else {
            MUTED
        };
        segs.push(
            div()
                .w(px(14.))
                .h(px(6.))
                .rounded_sm()
                .bg(rgb(color))
                .into_any(),
        );
    }
    div()
        .id(format!("scope-progress-{scope_id}"))
        .debug_selector(move || format!("scope-progress-{scope_id}"))
        .flex()
        .flex_row()
        .gap_1()
        .children(segs)
        .into_any()
}

/// kind 分布行：这个 scope 里各执行方式各几个，如「llm 4 · command 1 · human 2」。
/// 该 scope 还没有任务时返回 None（不渲染空行）。只读、不可点。
pub(crate) fn orch_scope_kind_dist(all_tasks: &[Value], scope_id: &str) -> Option<AnyElement> {
    let mut llm = 0usize;
    let mut command = 0usize;
    let mut human = 0usize;
    for t in all_tasks
        .iter()
        .filter(|t| t["scopeId"].as_str() == Some(scope_id))
    {
        match t["kind"].as_str().unwrap_or("") {
            "command" => command += 1,
            "human" => human += 1,
            _ => llm += 1,
        }
    }
    let total = llm + command + human;
    if total == 0 {
        return None;
    }
    Some(
        div()
            .id(format!("scope-kinddist-{scope_id}"))
            .debug_selector(move || format!("scope-kinddist-{scope_id}"))
            .text_xs()
            .text_color(rgb(MUTED))
            .child(SharedString::from(format!(
                "llm {llm} · command {command} · human {human}"
            )))
            .into_any(),
    )
}

impl ApiaristView {
    /// 删除二次确认条：只在 `orch_scope_delete` 指向这张卡时出现。
    ///
    /// 文案照内核实际语义写——`orchestration/scope/delete` 是**软删除**
    /// （status → `deleted`），任务与事件仍留在账本里，不物理清除。
    pub(crate) fn render_orch_delete_confirm(
        &self,
        view: &Entity<Self>,
        s: &Value,
    ) -> Vec<AnyElement> {
        let sid = s["id"].as_str().unwrap_or("");
        if self.orch_scope_delete.as_deref() != Some(sid) {
            return Vec::new();
        }
        let confirm_view = view.clone();
        let cancel_view = view.clone();
        let confirm_id = sid.to_string();
        vec![
            div()
                .text_xs()
                .text_color(rgb(DANGER))
                .child(SharedString::from(
                    "删除后编排置为「已删除」（软删除），其任务与事件仍保留在账本里。",
                ))
                .into_any(),
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(
                    div()
                        .id(format!("scope-delete-confirm-{sid}"))
                        .debug_selector(move || format!("scope-delete-confirm-{sid}"))
                        // F5：破坏性操作按钮不得被压窄到文案截断——nowrap 保文案，
                        // px_3 加大命中面。
                        .whitespace_nowrap()
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(DANGER))
                        .text_xs()
                        .text_color(rgb(BG))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            let id = confirm_id.clone();
                            AppContext::update_entity(cx, &confirm_view, |this, cx| {
                                this.scope_delete_confirm(id, cx);
                            });
                        })
                        .child("确认删除"),
                )
                .child(
                    div()
                        .id(format!("scope-delete-cancel-{sid}"))
                        .debug_selector(move || format!("scope-delete-cancel-{sid}"))
                        .whitespace_nowrap()
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(BORDER))
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &cancel_view, |this, cx| {
                                this.scope_delete_cancel(cx);
                            });
                        })
                        .child("取消"),
                )
                .into_any(),
        ]
    }
}
