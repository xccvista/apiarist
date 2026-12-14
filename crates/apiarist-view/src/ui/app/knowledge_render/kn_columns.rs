//! 知识页三列主体（kn-scroll）：源文档 / 定稿快照 / 知识卡与 Provenance。

use crate::ui::*;
use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::InteractiveElement;

impl ApiaristView {
    /// 三列主体：左「源文档 · 可编辑」、中「定稿快照 · 只读」、右「知识卡与 Provenance」。
    pub(super) fn render_kn_columns(&mut self, view: &Entity<Self>) -> AnyElement {
        let view = view.clone();
        let source_rows = self.render_kn_source_rows(&view);
        let new_src_bar = self.render_kn_source_bar(&view);
        let editor = self.render_kn_source_editor(&view);
        let snapshot_rows = self.render_kn_snapshot_rows(&view);
        let (lock_btn, regen_btn) = self.render_kn_snapshot_buttons(&view);
        let pending_rows = self.render_kn_pending_rows(&view);
        let card_rows = self.render_kn_card_rows(&view);
        let source_count = format!(
            "{} 份 · {} 处改动",
            self.kn_sources.len(),
            self.kn_summary["dirty_count"].as_i64().unwrap_or(0)
        );
        div()
            .id("kn-scroll")
            .debug_selector(|| "kn-scroll".to_string())
            .flex()
            .flex_row()
            .flex_1()
            .min_h(px(0.))
            .gap_3()
            .child(
                div()
                    .id("kn-sources")
                    .debug_selector(|| "kn-sources".to_string())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_2()
                    .overflow_y_scroll()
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
                                    .child(SharedString::from("源文档 · 可编辑")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child(SharedString::from(source_count)),
                            )
                            .children(new_src_bar),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(
                                "保存只更新工作副本并标记未派生改动，不改写已锁定快照",
                            )),
                    )
                    .child(editor)
                    .children(source_rows),
            )
            .child(
                div()
                    .id("kn-snapshots")
                    .debug_selector(|| "kn-snapshots".to_string())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_2()
                    .overflow_y_scroll()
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
                                    .child(SharedString::from("定稿快照 · 只读")),
                            )
                            .child(lock_btn)
                            .child(regen_btn),
                    )
                    .children(snapshot_rows),
            )
            .child(
                div()
                    .id("kn-cards")
                    .debug_selector(|| "kn-cards".to_string())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w(px(0.))
                    .gap_2()
                    .overflow_y_scroll()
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
                                    .child(SharedString::from("知识卡与 Provenance")),
                            )
                            .child({
                                let toggle_view = view.clone();
                                div()
                                    .id("kn-new-card")
                                    .debug_selector(|| "kn-new-card".to_string())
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
                                            this.kn_new_card_open = !this.kn_new_card_open;
                                            cx.notify();
                                        });
                                    })
                                    .child(SharedString::from("新建知识卡"))
                            }),
                    )
                    .children(if self.kn_new_card_open {
                        let confirm_view = view.clone();
                        vec![div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(Input::new(&self.kn_new_card_title))
                            .child(Textarea::new(&self.kn_new_card_body).w_full().h(px(80.)))
                            .child(
                                div()
                                    .id("kn-new-card-confirm")
                                    .debug_selector(|| "kn-new-card-confirm".to_string())
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(rgb(ACCENT))
                                    .text_xs()
                                    .text_color(rgb(BG))
                                    .cursor_pointer()
                                    .on_click(move |_, _, cx| {
                                        AppContext::update_entity(cx, &confirm_view, |this, cx| {
                                            this.create_kn_card(cx);
                                        });
                                    })
                                    .child(SharedString::from("创建")),
                            )
                            .into_any()]
                    } else {
                        Vec::new()
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(
                                "draft / conflict / unknown 不进入确认结论，计入待裁定",
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(WARN))
                                    .child(SharedString::from(format!(
                                        "待裁定 · {}",
                                        self.kn_pending.len()
                                    ))),
                            )
                            .children(pending_rows),
                    )
                    .children(card_rows),
            )
            .child(self.render_kn_provenance(&view))
            .into_any()
    }
}
