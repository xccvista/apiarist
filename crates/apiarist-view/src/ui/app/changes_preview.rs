//! 改动预览弹窗（#84）：按目录聚合改动、目录级裁定状态与弹窗渲染。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::Value;

use super::changes_group::{dir_review_state, group_changes_by_dir};

use crate::ui::*;

impl ApiaristView {
    /// 改动预览弹窗（#84，原型 5146）：按目录列文件、点文件看 diff、底部就地确认 / 驳回。
    ///
    /// 数据全部来自已加载的 `changes` / `change_dirs` / `changes_detail`，**不发新 RPC**；
    /// 确认 / 驳回走的仍是「改动」页同一个 `changeset/review`。
    pub(crate) fn render_changes_preview(&mut self, view: &Entity<Self>) -> AnyElement {
        let dir = self.overlay.preview_dir.clone().unwrap_or_default();
        let state = dir_review_state(&self.change_dirs, &dir);
        let files = group_changes_by_dir(&self.changes)
            .into_iter()
            .find(|(d, _)| d == &dir)
            .map(|(_, files)| files)
            .unwrap_or_default();
        let title = if dir.is_empty() {
            "改动预览".to_string()
        } else {
            format!("改动预览 · {dir}")
        };

        let mut rows: Vec<AnyElement> = Vec::new();
        for c in &files {
            let path = c
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_string();
            let add = c.get("additions").and_then(Value::as_i64).unwrap_or(0);
            let del = c.get("deletions").and_then(Value::as_i64).unwrap_or(0);
            let id = c
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let selected = self.changes_selected.as_deref() == Some(id.as_str());
            let click_view = view.clone();
            let click_id = id.clone();
            rows.push(
                div()
                    .id(format!("change-preview-file-{id}"))
                    .debug_selector(|| format!("change-preview-file-{id}"))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .bg(rgb(if selected { USER_BUBBLE } else { BG }))
                    .on_click(move |_, _, cx| {
                        let id = click_id.clone();
                        AppContext::update_entity(cx, &click_view, |this, cx| {
                            this.select_change(id, cx);
                        });
                    })
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from(path)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(format!("+{add}/-{del}"))),
                    )
                    .into_any(),
            );
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("该目录没有可预览的改动")
                    .into_any(),
            );
        }

        // 只展示属于当前目录的详情，避免切目录后看到上一个目录的 diff。
        let detail_dir = self
            .changes_detail
            .as_ref()
            .and_then(|d| d.get("dir"))
            .and_then(Value::as_str)
            .unwrap_or("");
        let diff = if detail_dir == dir {
            self.render_changes_diff()
        } else {
            div().into_any()
        };

        let (state_text, tone) = match state {
            "approved" => ("已确认", OK),
            "rejected" => ("已驳回", DANGER),
            _ => ("待确认", WARN),
        };
        let close_view = view.clone();
        let mut footer: Vec<AnyElement> = vec![
            div().flex_1().into_any(),
            div()
                .id("changes-preview-close")
                .debug_selector(|| "changes-preview-close".to_string())
                .px_2()
                .py_1()
                .rounded_md()
                .border_1()
                .border_color(rgb(BORDER))
                .text_xs()
                .text_color(rgb(MUTED))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    AppContext::update_entity(cx, &close_view, |this, cx| {
                        this.close_modal(cx);
                    });
                })
                .child("稍后")
                .into_any(),
        ];
        if state == "pending" {
            let reject_view = view.clone();
            let reject_dir = dir.clone();
            footer.push(
                div()
                    .id("changes-preview-reject")
                    .debug_selector(|| "changes-preview-reject".to_string())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        let d = reject_dir.clone();
                        AppContext::update_entity(cx, &reject_view, |this, cx| {
                            this.review_change_dir(d, "rejected", cx);
                        });
                    })
                    .child("驳回")
                    .into_any(),
            );
            let approve_view = view.clone();
            let approve_dir = dir.clone();
            footer.push(
                div()
                    .id("changes-preview-approve")
                    .debug_selector(|| "changes-preview-approve".to_string())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(ACCENT))
                    .text_xs()
                    .text_color(rgb(PANEL))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        let d = approve_dir.clone();
                        AppContext::update_entity(cx, &approve_view, |this, cx| {
                            this.review_change_dir(d, "approved", cx);
                        });
                    })
                    .child("确认本目录")
                    .into_any(),
            );
        }

        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from(title)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(tone))
                            .child(SharedString::from(state_text)),
                    ),
            )
            .child(
                div()
                    .id("changes-preview-files")
                    .debug_selector(|| "changes-preview-files".to_string())
                    .flex()
                    .flex_col()
                    .gap_1()
                    .max_h(px(240.))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(diff)
            .child(div().flex().flex_row().gap_2().children(footer))
            .into_any()
    }
}
