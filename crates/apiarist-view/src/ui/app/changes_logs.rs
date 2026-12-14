//! 变更列表与日志列表渲染。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::app::changes_group::{dir_review_state, group_changes_by_dir};
use crate::ui::*;

impl ApiaristView {
    pub(crate) fn render_changes_list(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let mut nodes: Vec<AnyElement> = Vec::new();
        if self.changes.is_empty() {
            nodes.push(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(
                        "本会话尚无文件改动；exec 命令的副作用不计入",
                    ))
                    .into_any(),
            );
            return nodes;
        }
        for (dir, items) in group_changes_by_dir(&self.changes) {
            let state = dir_review_state(&self.change_dirs, &dir);
            let mut head = div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(SharedString::from(format!(
                    "{}（{} 个文件）",
                    dir,
                    items.len()
                )))
                .child(SharedString::from(match state {
                    "approved" => "已确认",
                    "rejected" => "已驳回",
                    _ => "待确认",
                }));
            // #84：目录级预览弹窗入口（原型 5146 的「改动预览 · 目录」）。
            let preview_view = view.clone();
            let preview_dir = dir.clone();
            head = head.child(
                div()
                    .id(format!("change-preview-{dir}"))
                    .debug_selector(|| format!("change-preview-{dir}"))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .cursor_pointer()
                    .child(SharedString::from("预览"))
                    .on_click(move |_, _, cx| {
                        let d = preview_dir.clone();
                        AppContext::update_entity(cx, &preview_view, |this, cx| {
                            this.overlay.preview_dir = Some(d);
                            this.modal = Some(ModalKind::ChangesPreview);
                            cx.notify();
                        });
                    }),
            );
            if state == "pending" {
                let v1 = view.clone();
                let v2 = view.clone();
                let d1 = dir.clone();
                let d2 = dir.clone();
                head = head
                    .child(
                        div()
                            .id(format!("change-approve-{dir}"))
                            .debug_selector(|| format!("change-approve-{dir}"))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .child(SharedString::from("确认本目录"))
                            .on_click(move |_, _, cx| {
                                let d = d1.clone();
                                AppContext::update_entity(cx, &v1, |this, cx| {
                                    this.review_change_dir(d, "approved", cx);
                                });
                            }),
                    )
                    .child(
                        div()
                            .id(format!("change-reject-{dir}"))
                            .debug_selector(|| format!("change-reject-{dir}"))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .cursor_pointer()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .child(SharedString::from("驳回"))
                            .on_click(move |_, _, cx| {
                                let d = d2.clone();
                                AppContext::update_entity(cx, &v2, |this, cx| {
                                    this.review_change_dir(d, "rejected", cx);
                                });
                            }),
                    );
            }
            nodes.push(head.into_any());
            for c in items {
                let path = c
                    .get("path")
                    .and_then(|p| p.as_str())
                    .unwrap_or("?")
                    .to_string();
                let fname = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_string();
                let add = c.get("additions").and_then(|a| a.as_i64()).unwrap_or(0);
                let del = c.get("deletions").and_then(|d| d.as_i64()).unwrap_or(0);
                let id = c
                    .get("id")
                    .and_then(|i| i.as_str())
                    .unwrap_or("")
                    .to_string();
                let v = view.clone();
                let row_id = id.clone();
                let selected = self.changes_selected.as_deref() == Some(id.as_str());
                nodes.push(
                    div()
                        .id(format!("change-row-{id}"))
                        .debug_selector(|| format!("change-row-{id}"))
                        .flex()
                        .flex_row()
                        .justify_between()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(rgb(if selected { USER_BUBBLE } else { BG }))
                        .border_1()
                        .border_color(rgb(if selected { ACCENT } else { BORDER }))
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &v, |this, cx| {
                                this.select_change(row_id.clone(), cx);
                            });
                        })
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(TEXT))
                                .child(SharedString::from(fname)),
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
        }
        if self.changes_detail.is_some() {
            nodes.push(self.render_changes_diff());
        }
        if self.changes_cursor.is_some() {
            let v = view.clone();
            nodes.push(
                div()
                    .id("load-more-changes")
                    .debug_selector(|| "load-more-changes".to_string())
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(ACCENT))
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &v, |this, cx| {
                            this.load_more_changes(cx);
                        });
                    })
                    .child(SharedString::from("加载更多"))
                    .into_any(),
            );
        }
        nodes
    }

    pub(crate) fn render_logs_list(&self) -> Vec<AnyElement> {
        let mut nodes: Vec<AnyElement> = Vec::new();
        let logs: Vec<&MessageItem> = self
            .messages
            .iter()
            .filter(|m| matches!(m.role.as_str(), "tool" | "permission" | "error"))
            .collect();
        if logs.is_empty() {
            nodes.push(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from("本会话尚无工具/权限日志"))
                    .into_any(),
            );
            return nodes;
        }
        for m in logs {
            nodes.push(
                div()
                    .text_xs()
                    .text_color(rgb(TEXT))
                    .font_family("monospace")
                    .child(SharedString::from(m.content.clone()))
                    .into_any(),
            );
        }
        nodes
    }
}
