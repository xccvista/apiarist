//! IME 合成期守卫：候选词未上屏时，Enter 属于输入法，不算「发送」。

use gpui_kit::component::input::TextareaState;
use gpui_kit::*;

/// 输入框是否处于输入法合成态（存在未上屏的候选文本）。
///
/// 为什么要在视图侧兜一层：`submit_on_enter(true)` 之后，Enter 一律走
/// `InputEvent::PressEnter`，而 gpui-base 的 `enter()` 只处理换行/提交，
/// 不看合成态（`input/base/state.rs` 里只有 `escape()` 会 `unmark_text`）。
/// Linux/IBus 会把候选确认键吃掉，Windows/macOS 的 IME 却可能把它同时投给
/// 输入框——结果就是半截拼音被当成正经消息发出去。判据取公开口
/// `EntityInputHandler::marked_text_range`（背后即 `ime_marked_range`），
/// 不改上游、不加依赖。
pub(crate) fn ime_composing(
    state: &Entity<TextareaState>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    state.update(cx, |state, cx| {
        state.marked_text_range(window, cx).is_some()
    })
}
