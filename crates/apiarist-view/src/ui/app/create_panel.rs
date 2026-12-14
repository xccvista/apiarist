//! 新建面板。

use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::*;

impl ApiaristView {
    /// 编排页「新建编排」内联面板：标题 / mode / joinSemantics / maxTasks / concurrency。
    pub(crate) fn render_create_panel(&mut self, view: &Entity<Self>) -> AnyElement {
        let toggle_view = view.clone();
        let toggle = div()
            .id("orch-create-toggle")
            .debug_selector(|| "orch-create-toggle".to_string())
            .px_2()
            .py_1()
            .rounded_full()
            .border_1()
            .border_color(rgb(ACCENT))
            .text_xs()
            .text_color(rgb(ACCENT))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                AppContext::update_entity(cx, &toggle_view, |this, cx| {
                    this.orch_create_draft.open = !this.orch_create_draft.open;
                    this.orch_create_draft.error = None;
                    cx.notify();
                });
            })
            .child(SharedString::from(if self.orch_create_draft.open {
                "收起新建"
            } else {
                "新建编排"
            }));
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .child(toggle);
        if !self.orch_create_draft.open {
            return panel.into_any();
        }
        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from("标题")),
                )
                .child(Input::new(&self.orch_create_draft.name)),
        );
        // mode 选择（fanout / pipeline / copilot / custom）
        let mut mode_row = div().flex().flex_row().gap_1();
        for m in ["fanout", "pipeline", "copilot", "custom"] {
            let active = self.orch_create_draft.mode == m;
            let mv = view.clone();
            let m_str = m.to_string();
            mode_row = mode_row.child(
                div()
                    .id(format!("orch-create-mode-{m}"))
                    .debug_selector(|| format!("orch-create-mode-{m}"))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if active { ACCENT } else { BORDER }))
                    .bg(rgb(if active { USER_BUBBLE } else { BG }))
                    .text_xs()
                    .text_color(rgb(if active { ACCENT } else { MUTED }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &mv, |this, cx| {
                            this.orch_create_draft.mode = m_str.clone();
                            cx.notify();
                        });
                    })
                    .child(SharedString::from(m)),
            );
        }
        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from("mode")),
                )
                .child(mode_row),
        );
        // joinSemantics 选择（all / any / quorum）
        let mut join_row = div().flex().flex_row().gap_1();
        for (j, sel) in [
            ("all", "orch-create-join-all"),
            ("any", "orch-create-join-any"),
            ("quorum", "orch-create-join-quorum"),
        ] {
            let active = self.orch_create_draft.join == j;
            let jv = view.clone();
            let j_str = j.to_string();
            join_row = join_row.child(
                div()
                    .id(sel)
                    .debug_selector(move || sel.to_string())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if active { ACCENT } else { BORDER }))
                    .bg(rgb(if active { USER_BUBBLE } else { BG }))
                    .text_xs()
                    .text_color(rgb(if active { ACCENT } else { MUTED }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &jv, |this, cx| {
                            this.orch_create_draft.join = j_str.clone();
                            cx.notify();
                        });
                    })
                    .child(SharedString::from(j)),
            );
        }
        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from("joinSemantics")),
                )
                .child(join_row),
        );
        panel = panel.child(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(SharedString::from("maxTasks")),
                        )
                        .child(Input::new(&self.orch_create_draft.max_tasks)),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .flex_1()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(SharedString::from("concurrency")),
                        )
                        .child(Input::new(&self.orch_create_draft.concurrency)),
                ),
        );
        // 子任务编辑区（台账 C5b）：标题 / kind / model / command 行，提交走 tasks[]。
        panel = panel.child(self.render_create_tasks(view));
        let submit_view = view.clone();
        panel = panel.child(
            Button::new("orch-create-submit")
                .debug_selector(|| "orch-create-submit".to_string())
                .label("创建编排")
                .on_click(move |_, _, cx| {
                    AppContext::update_entity(cx, &submit_view, |this, cx| {
                        this.create_orchestration(cx);
                    });
                }),
        );
        if let Some(err) = &self.orch_create_draft.error {
            panel = panel.child(
                div()
                    .text_xs()
                    .text_color(rgb(DANGER))
                    .child(SharedString::from(err.clone())),
            );
        }
        panel.into_any()
    }
}
