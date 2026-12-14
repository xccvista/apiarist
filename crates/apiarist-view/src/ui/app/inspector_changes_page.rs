//! 检查器「改动」页：按目录聚合展示改动，可预览 diff、确认或驳回。
//!
//! 主区「改动」页签继续保留明细；本页提供原型要求的会话内入口。

use gpui_kit::StatefulInteractiveElement;

use crate::ui::*;
use crate::*;

impl ApiaristView {
    /// 从检查器「改动」页打开目录级预览弹窗（#84，原型 5146 的主要入口）。
    pub(crate) fn inspector_preview_dir_diff(&mut self, dir: String, cx: &mut Context<Self>) {
        self.overlay.preview_dir = Some(dir);
        self.modal = Some(ModalKind::ChangesPreview);
        cx.notify();
    }

    pub(crate) fn render_changes_page(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        if self.change_dirs.is_empty() {
            out.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("本会话暂无落盘改动。")
                    .into_any(),
            );
        }
        for d in &self.change_dirs {
            let dir = d.get("dir").and_then(|v| v.as_str()).unwrap_or("");
            let state = d.get("state").and_then(|v| v.as_str()).unwrap_or("pending");
            let files = d.get("files").and_then(|v| v.as_i64()).unwrap_or(0);
            let add = d.get("additions").and_then(|v| v.as_i64()).unwrap_or(0);
            let del = d.get("deletions").and_then(|v| v.as_i64()).unwrap_or(0);
            let preview_view = view.clone();
            let preview_dir = dir.to_string();
            let mut row = div()
                .id(format!("insp-change-{dir}"))
                .debug_selector(|| format!("insp-change-{dir}"))
                .flex()
                .flex_col()
                .gap_1()
                .px_2()
                .py_2()
                .rounded_md()
                .bg(rgb(PANEL))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_xs()
                        .text_color(rgb(if state == "pending" { WARN } else { OK }))
                        .child(SharedString::from(tail(dir, 40)))
                        .child(SharedString::from(if state == "pending" {
                            "待审阅"
                        } else {
                            "已裁定"
                        })),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(format!(
                            "{files} 个文件 · +{add} −{del}"
                        ))),
                )
                .child(
                    div()
                        .id(format!("insp-diff-{dir}"))
                        .debug_selector(|| format!("insp-diff-{dir}"))
                        .text_xs()
                        .text_color(rgb(ACCENT))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &preview_view, |this, cx| {
                                this.inspector_preview_dir_diff(preview_dir.clone(), cx);
                            });
                        })
                        .child("diff 预览"),
                );
            if state == "pending" {
                let ok_view = view.clone();
                let ok_dir = dir.to_string();
                let no_view = view.clone();
                let no_dir = dir.to_string();
                row = row.child(
                    div()
                        .flex()
                        .gap_2()
                        .child(
                            div()
                                .id(format!("insp-change-ok-{ok_dir}"))
                                .debug_selector(|| format!("insp-change-ok-{ok_dir}"))
                                .text_xs()
                                .text_color(rgb(OK))
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &ok_view, |this, cx| {
                                        this.review_change_dir(ok_dir.clone(), "approved", cx)
                                    });
                                })
                                .child("确认改动"),
                        )
                        .child(
                            div()
                                .id(format!("insp-change-no-{no_dir}"))
                                .debug_selector(|| format!("insp-change-no-{no_dir}"))
                                .text_xs()
                                .text_color(rgb(DANGER))
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &no_view, |this, cx| {
                                        this.review_change_dir(no_dir.clone(), "rejected", cx)
                                    });
                                })
                                .child("驳回"),
                        ),
                );
            }
            out.push(row.into_any());
        }
        out.push(
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child("按目录聚合，不逐条刷屏；所有写操作都有结构化审计事件。")
                .into_any(),
        );
        out
    }
}
