use crate::ui::*;
use crate::*;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::InteractiveElement;

impl ApiaristView {
    pub(super) fn render_kn_source_rows(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let view = view.clone();
        let mut source_rows: Vec<AnyElement> = Vec::new();
        for src in &self.kn_sources {
            let edit_view = view.clone();
            let edit_id = src["id"].as_str().unwrap_or("").to_string();
            let edit_body = src["body"].as_str().unwrap_or("").to_string();
            let dirty = src["dirty"].as_bool().unwrap_or(false);
            let has_snapshot = self.kn_summary["locked_count"].as_i64().unwrap_or(0) > 0;
            let (badge, badge_color) = if dirty {
                ("有未派生改动", WARN)
            } else if has_snapshot {
                ("已派生", OK)
            } else {
                ("未派生", MUTED)
            };
            let mut meta: Vec<AnyElement> = Vec::new();
            let path = src["path"].as_str().unwrap_or("");
            if !path.is_empty() {
                meta.push(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(path.to_string()))
                        .into_any(),
                );
            }
            let updated_at = src["updated_at"].as_i64().unwrap_or(0);
            let time_label = super::kn_time::kn_time_label(updated_at);
            if !time_label.is_empty() {
                meta.push(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(format!("编辑于 {time_label}")))
                        .into_any(),
                );
            }
            meta.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(clip(
                        src["body"].as_str().unwrap_or(""),
                        160,
                    )))
                    .into_any(),
            );
            source_rows.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(TEXT))
                                    .child(SharedString::from(
                                        src["name"].as_str().unwrap_or("").to_string(),
                                    )),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(badge_color))
                                    .child(SharedString::from(badge.to_string())),
                            )
                            .child(div().flex_1())
                            .child(
                                div()
                                    .id(format!("kn-edit-{edit_id}"))
                                    .debug_selector(|| format!("kn-edit-{edit_id}"))
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(rgb(PANEL))
                                    .text_xs()
                                    .text_color(rgb(ACCENT))
                                    .cursor_pointer()
                                    .on_click(move |_, window, cx| {
                                        let id = edit_id.clone();
                                        let body = edit_body.clone();
                                        AppContext::update_entity(cx, &edit_view, |this, cx| {
                                            this.kn_start_edit(
                                                id.clone(),
                                                body.clone(),
                                                window,
                                                cx,
                                            );
                                        });
                                    })
                                    .child(SharedString::from("编辑")),
                            ),
                    )
                    .children(meta)
                    .into_any(),
            );
        }
        if source_rows.is_empty() {
            source_rows.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from("（没有源文档）"))
                    .into_any(),
            );
        }
        source_rows
    }

    pub(super) fn render_kn_source_bar(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let view = view.clone();
        // 源文档编辑器：保存走写意图 + 审计，不直接改快照。
        let mut new_src_bar: Vec<AnyElement> = Vec::new();
        {
            let toggle_view = view.clone();
            new_src_bar.push(
                div()
                    .id("kn-new-src")
                    .debug_selector(|| "kn-new-src".to_string())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(ACCENT))
                    .text_xs()
                    .text_color(rgb(ACCENT))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &toggle_view, |this, cx| {
                            this.kn_new_src_open = !this.kn_new_src_open;
                            cx.notify();
                        });
                    })
                    .child(SharedString::from("新建源文档"))
                    .into_any(),
            );
        }
        if self.kn_new_src_open {
            let confirm_view = view.clone();
            new_src_bar.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Input::new(&self.kn_new_src_name))
                    .child(Textarea::new(&self.kn_new_src_body).w_full().h(px(90.)))
                    .child(
                        div()
                            .id("kn-new-src-confirm")
                            .debug_selector(|| "kn-new-src-confirm".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(ACCENT))
                            .text_xs()
                            .text_color(rgb(BG))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &confirm_view, |this, cx| {
                                    this.create_kn_source(cx);
                                });
                            })
                            .child(SharedString::from("创建")),
                    )
                    .into_any(),
            );
        }
        new_src_bar
    }

    pub(super) fn render_kn_source_editor(&self, view: &Entity<Self>) -> AnyElement {
        let view = view.clone();
        let editor: AnyElement = if let Some(editing) = self.kn_edit_source.clone() {
            let save_view = view.clone();
            let cancel_view = view.clone();
            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(ACCENT))
                .bg(rgb(PANEL))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(ACCENT))
                        .child(SharedString::from(format!("编辑源文档 · {editing}"))),
                )
                .child(Textarea::new(&self.kn_edit_state).w_full().h(px(140.)))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            div()
                                .id("kn-source-save")
                                .debug_selector(|| "kn-source-save".to_string())
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(rgb(ACCENT))
                                .text_xs()
                                .text_color(rgb(BG))
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &save_view, |this, cx| {
                                        this.kn_save_source(cx);
                                    });
                                })
                                .child(SharedString::from("保存源文档")),
                        )
                        .child(
                            div()
                                .id("kn-source-cancel")
                                .debug_selector(|| "kn-source-cancel".to_string())
                                .px_2()
                                .py_1()
                                .rounded_md()
                                .bg(rgb(PANEL))
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &cancel_view, |this, cx| {
                                        this.kn_edit_source = None;
                                        cx.notify();
                                    });
                                })
                                .child(SharedString::from("取消")),
                        ),
                )
                .into_any()
        } else {
            div().into_any()
        };
        editor
    }
}
