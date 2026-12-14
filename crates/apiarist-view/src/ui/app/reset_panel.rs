//! 重置面板。

use gpui_kit::component::button::Button;

use crate::ui::*;

impl ApiaristView {
    pub(crate) fn render_reset_panel(&self, view: &Entity<Self>) -> AnyElement {
        let reset_view = view.clone();
        let cancel_view = view.clone();
        let confirm = self.orch_reset_confirm;
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_lg()
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .child(
                div().flex().flex_row().gap_2().items_center().child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(DANGER))
                        .child(SharedString::from("危险操作 · 重置编排")),
                ),
            );
        if !confirm {
            panel = panel.child(
                Button::new("orch-reset")
                    .debug_selector(|| "orch-reset".to_string())
                    .label("重置编排")
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &reset_view, |this, cx| {
                            this.run_reset_orchestration(cx);
                        });
                    }),
            );
        } else {
            panel = panel
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(DANGER))
                        .child(SharedString::from(
                            "将清空当前项目的编排状态，此操作不可撤销。",
                        )),
                )
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            Button::new("orch-reset-confirm")
                                .debug_selector(|| "orch-reset-confirm".to_string())
                                .label("确认重置")
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &reset_view, |this, cx| {
                                        this.run_reset_orchestration(cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("orch-reset-cancel")
                                .debug_selector(|| "orch-reset-cancel".to_string())
                                .label("取消")
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &cancel_view, |this, cx| {
                                        this.cancel_reset_orchestration(cx);
                                    });
                                }),
                        ),
                );
        }
        panel.into_any()
    }
}
