//! 角色区块内的行内按钮与编辑区渲染。

use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::test_selectors as sel;
use crate::ui::*;

impl ApiaristView {
    /// 行内动作按钮：统一挂 selector 并转发到视图动作。
    pub(crate) fn role_button(
        &self,
        view: &Entity<Self>,
        selector: String,
        label: &'static str,
        color: u32,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let rv = view.clone();
        let id = selector.clone();
        div()
            .id(selector)
            .debug_selector(|| id.clone())
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(PANEL))
            .text_xs()
            .text_color(rgb(color))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                AppContext::update_entity(cx, &rv, |this, cx| {
                    action(this, cx);
                });
            })
            .child(SharedString::from(label))
            .into_any()
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn render_role_editor(
        &self,
        view: &Entity<Self>,
        ed: &RoleEditor,
        confirm: bool,
        name_input: &Entity<gpui_kit::component::input::InputState>,
        model_input: &Entity<gpui_kit::component::input::InputState>,
        prompt_input: &Entity<gpui_kit::component::input::TextareaState>,
    ) -> AnyElement {
        let title = if ed.copy_from.is_some() {
            "复制为新角色"
        } else if ed.role_id.is_some() {
            "编辑角色"
        } else {
            "新建角色"
        };
        let mut children: Vec<AnyElement> = Vec::new();
        children.push(
            div()
                .text_sm()
                .text_color(rgb(TEXT))
                .child(SharedString::from(title))
                .into_any(),
        );
        if let Some(err) = &ed.error {
            if ed.conflict_revision.is_none() {
                children.push(
                    div()
                        .id(sel::ROLE_EDITOR_ERROR)
                        .debug_selector(|| sel::ROLE_EDITOR_ERROR.to_string())
                        .text_xs()
                        .text_color(rgb(DANGER))
                        .child(SharedString::from(err.clone()))
                        .into_any(),
                );
            }
        }
        if let Some(revision) = ed.conflict_revision {
            let msg = ed.error.clone().unwrap_or_default();
            let reload_view = view.clone();
            children.push(
                div()
                    .id(sel::ROLE_EDITOR_CONFLICT)
                    .debug_selector(|| sel::ROLE_EDITOR_CONFLICT.to_string())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(WARN))
                            .child(SharedString::from(format!(
                                "{msg}（当前修订 {revision}，草稿已保留）"
                            ))),
                    )
                    .child(
                        div()
                            .id(sel::ROLE_EDITOR_RELOAD)
                            .debug_selector(|| sel::ROLE_EDITOR_RELOAD.to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &reload_view, |this, cx| {
                                    this.role_reload_conflict(cx);
                                });
                            })
                            .child(SharedString::from("回读最新")),
                    )
                    .into_any(),
            );
        }
        children.push(
            div()
                .id(sel::ROLE_EDITOR_NAME)
                .debug_selector(|| sel::ROLE_EDITOR_NAME.to_string())
                .child(Input::new(name_input).w_full())
                .into_any(),
        );
        children.push(
            div()
                .id(sel::ROLE_EDITOR_MODEL)
                .debug_selector(|| sel::ROLE_EDITOR_MODEL.to_string())
                .child(Input::new(model_input).w_full())
                .into_any(),
        );
        children.push(
            div()
                .id(sel::ROLE_EDITOR_PROMPT)
                .debug_selector(|| sel::ROLE_EDITOR_PROMPT.to_string())
                .child(Textarea::new(prompt_input).w_full().h(px(110.)))
                .into_any(),
        );
        if ed.copy_from.is_some() {
            children.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(
                        "复制保存后生成独立角色；模型与指令沿用已保存内容，可在保存后继续编辑",
                    ))
                    .into_any(),
            );
        }
        let save_view = view.clone();
        let cancel_view = view.clone();
        children.push(
            div()
                .flex()
                .flex_row()
                .gap_2()
                .child(
                    div()
                        .id(sel::ROLE_EDITOR_SAVE)
                        .debug_selector(|| sel::ROLE_EDITOR_SAVE.to_string())
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(ACCENT))
                        .text_xs()
                        .text_color(rgb(BG))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &save_view, |this, cx| {
                                this.role_save(cx);
                            });
                        })
                        .child(SharedString::from("保存")),
                )
                .child(
                    div()
                        .id(sel::ROLE_EDITOR_CANCEL)
                        .debug_selector(|| sel::ROLE_EDITOR_CANCEL.to_string())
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
                                this.role_editor_cancel(cx);
                            });
                        })
                        .child(SharedString::from("取消")),
                )
                .into_any(),
        );
        if confirm {
            let keep_view = view.clone();
            let discard_view = view.clone();
            children.push(
                div()
                    .id(sel::ROLE_EDITOR_CONFIRM)
                    .debug_selector(|| sel::ROLE_EDITOR_CONFIRM.to_string())
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(WARN))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from(
                                "有未保存修改：继续编辑保留当前输入；放弃修改将丢弃未保存内容",
                            )),
                    )
                    .child(
                        div()
                            .id(sel::ROLE_EDITOR_CONFIRM_KEEP)
                            .debug_selector(|| sel::ROLE_EDITOR_CONFIRM_KEEP.to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &keep_view, |this, cx| {
                                    this.role_confirm_keep(cx);
                                });
                            })
                            .child(SharedString::from("继续编辑")),
                    )
                    .child(
                        div()
                            .id(sel::ROLE_EDITOR_CONFIRM_DISCARD)
                            .debug_selector(|| sel::ROLE_EDITOR_CONFIRM_DISCARD.to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(WARN))
                            .text_xs()
                            .text_color(rgb(BG))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &discard_view, |this, cx| {
                                    this.role_confirm_discard(cx);
                                });
                            })
                            .child(SharedString::from("放弃修改")),
                    )
                    .into_any(),
            );
        }
        div()
            .id(sel::ROLE_EDITOR)
            .debug_selector(|| sel::ROLE_EDITOR.to_string())
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(ACCENT))
            .bg(rgb(PANEL))
            .children(children)
            .into_any()
    }
}
