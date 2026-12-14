//! 会话输入框（#42 多行化）与 IME 合成期守卫的行为级无头测试。
//!
//! 建窗方式沿用 `shell/ui_tests.rs` 的 `add_window_view` + `VisualTestContext`，
//! 预编辑态用 `EntityInputHandler::replace_and_mark_text_in_range` 真实置位
//! （即平台把输入法候选文本交给输入框的那条路），不手工改合成态字段。

#[cfg(test)]
mod composer_ime_tests {
    use crate::ui::ime_composing;
    use gpui::{Focusable, TestAppContext, VisualTestContext};
    use gpui_kit::component::input::{Enter, InputEvent, Textarea, TextareaState};
    use gpui_kit::{div, prelude::*, Context, Entity, EntityInputHandler, Render, Window};

    /// 会话输入框的行为复刻：与 `ui/app/init_events.rs` 的 `PressEnter` 分支
    /// 同一套判定（合成期先让路给输入法，再判空、再发送）。
    struct ComposerHarness {
        input: Entity<TextareaState>,
        sent: Vec<String>,
    }

    impl ComposerHarness {
        fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
            let input = cx.new(|cx| TextareaState::new(window, cx).rows(2).submit_on_enter(true));
            cx.subscribe_in(
                &input,
                window,
                move |this, _, ev: &InputEvent, window, cx| {
                    let InputEvent::PressEnter { secondary, shift } = ev else {
                        return;
                    };
                    if *secondary || *shift {
                        return;
                    }
                    if ime_composing(&this.input, window, cx) {
                        return;
                    }
                    let text = this.input.read(cx).value().to_string();
                    if text.trim().is_empty() {
                        return;
                    }
                    this.sent.push(text);
                },
            )
            .detach();
            Self {
                input,
                sent: Vec::new(),
            }
        }

        fn sent(&self) -> Vec<String> {
            self.sent.clone()
        }
    }

    impl Render for ComposerHarness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().size_full().child(Textarea::new(&self.input))
        }
    }

    fn redraw(vcx: &mut VisualTestContext) {
        vcx.update(|window, cx| {
            window.draw(cx).clear(cx);
        });
    }

    /// 把输入框聚焦，并按输入法预编辑的方式塞进候选文本（不上屏）。
    fn mark_preedit(vcx: &mut VisualTestContext, input: &Entity<TextareaState>, text: &str) {
        vcx.update(|window, cx| {
            input.update(cx, |input, cx| {
                input.focus_handle(cx).focus(window, cx);
                input.replace_and_mark_text_in_range(None, text, None, window, cx);
            });
        });
        redraw(vcx);
    }

    /// 直接投递 `Enter` action：测试平台的 `simulate_keystrokes("enter")` 会把
    /// enter 再当字符输入投一份换行符，混进正文里就看不出真实语义了。
    fn press_enter(harness: &Entity<ComposerHarness>, vcx: &mut VisualTestContext) {
        vcx.update(|window, cx| {
            harness.update(cx, |this, cx| {
                this.input.update(cx, |input, cx| {
                    input.focus_handle(cx).focus(window, cx);
                });
            });
            window.dispatch_action(
                Box::new(Enter {
                    secondary: false,
                    shift: false,
                }),
                cx,
            );
        });
        redraw(vcx);
    }

    /// 普通文本：Enter 即发送（`submit_on_enter(true)` 是 #42 的关键开关）。
    #[gpui::test]
    fn plain_enter_submits_draft(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (harness, vcx) = cx.add_window_view(ComposerHarness::new);
        redraw(vcx);
        let input = harness.read_with(&vcx.cx, |this, _| this.input.clone());
        vcx.update(|window, cx| {
            input.update(cx, |input, cx| {
                input.focus_handle(cx).focus(window, cx);
                input.replace_text_in_range(None, "跑一遍冒烟测试", window, cx);
            });
        });
        redraw(vcx);

        press_enter(&harness, vcx);

        assert_eq!(
            harness.read_with(&vcx.cx, |this, _| this.sent()),
            vec!["跑一遍冒烟测试".to_string()],
            "多行输入框的 Enter 必须仍然发送"
        );
    }

    /// 输入法合成中的 Enter 是候选词确认，不得当成「发送」。
    #[gpui::test]
    fn ime_composition_blocks_enter(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (harness, vcx) = cx.add_window_view(ComposerHarness::new);
        redraw(vcx);
        let input = harness.read_with(&vcx.cx, |this, _| this.input.clone());
        mark_preedit(vcx, &input, "你");

        vcx.update(|window, cx| {
            assert!(ime_composing(&input, window, cx), "预编辑文本应视为合成态");
        });
        press_enter(&harness, vcx);

        assert!(
            harness.read_with(&vcx.cx, |this, _| this.sent()).is_empty(),
            "合成期的 Enter 不得发送"
        );
    }

    /// 候选词上屏之后，同样一次 Enter 才真正把消息发出去。
    #[gpui::test]
    fn committed_preedit_submits_on_next_enter(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (harness, vcx) = cx.add_window_view(ComposerHarness::new);
        redraw(vcx);
        let input = harness.read_with(&vcx.cx, |this, _| this.input.clone());
        mark_preedit(vcx, &input, "你好");
        press_enter(&harness, vcx);
        assert!(
            harness.read_with(&vcx.cx, |this, _| this.sent()).is_empty(),
            "先确认合成期的 Enter 没有发送"
        );

        vcx.update(|window, cx| {
            input.update(cx, |input, cx| input.unmark_text(window, cx));
        });
        redraw(vcx);
        let committed = input.read_with(&vcx.cx, |input, _| input.value().to_string());
        assert!(
            committed.contains("你好"),
            "上屏后的候选词要留在输入框里，实得 {committed:?}"
        );

        press_enter(&harness, vcx);
        assert_eq!(
            harness.read_with(&vcx.cx, |this, _| this.sent()),
            vec![committed],
            "上屏后的 Enter 才发送"
        );
    }

    /// Shift+Enter 只换行，不触发发送。
    #[gpui::test]
    fn shift_enter_inserts_newline_without_submitting(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (harness, vcx) = cx.add_window_view(ComposerHarness::new);
        redraw(vcx);
        let input = harness.read_with(&vcx.cx, |this, _| this.input.clone());

        vcx.update(|window, cx| {
            input.update(cx, |input, cx| {
                input.focus_handle(cx).focus(window, cx);
                input.replace_text_in_range(None, "第一行", window, cx);
            });
        });
        redraw(vcx);

        vcx.update(|window, cx| {
            harness.update(cx, |this, cx| {
                this.input.update(cx, |input, cx| {
                    input.focus_handle(cx).focus(window, cx);
                });
            });
            window.dispatch_action(
                Box::new(Enter {
                    secondary: false,
                    shift: true,
                }),
                cx,
            );
        });
        redraw(vcx);

        assert!(
            harness.read_with(&vcx.cx, |this, _| this.sent()).is_empty(),
            "Shift+Enter 不应发送消息"
        );
        let value = input.read_with(&vcx.cx, |input, _| input.value().to_string());
        assert!(
            value.ends_with("\n"),
            "Shift+Enter 应在输入框末尾插入换行，实得 {value:?}"
        );
    }

    /// 空草稿按 Enter 不应发送。
    #[gpui::test]
    fn empty_draft_enter_does_not_submit(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (harness, vcx) = cx.add_window_view(ComposerHarness::new);
        redraw(vcx);

        press_enter(&harness, vcx);

        assert!(
            harness.read_with(&vcx.cx, |this, _| this.sent()).is_empty(),
            "空草稿按 Enter 不应发送消息"
        );
    }

    /// 合成期 Enter 只拦发送，不得改动预编辑正文。
    #[gpui::test]
    fn composition_guard_leaves_preedit_untouched(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let (harness, vcx) = cx.add_window_view(ComposerHarness::new);
        redraw(vcx);
        let input = harness.read_with(&vcx.cx, |this, _| this.input.clone());

        mark_preedit(vcx, &input, "你");
        press_enter(&harness, vcx);

        assert!(
            harness.read_with(&vcx.cx, |this, _| this.sent()).is_empty(),
            "合成期按 Enter 不应发送消息"
        );
        let value = input.read_with(&vcx.cx, |input, _| input.value().to_string());
        assert_eq!(value, "你", "合成期守卫不得改动预编辑正文");
    }
}
