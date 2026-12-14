//! 消息卡共用的小部件：正文行、代码块与标签行。

use crate::ui::*;

pub(crate) fn plain_text(text: &str) -> AnyElement {
    div()
        .text_xs()
        .text_color(rgb(TEXT))
        .child(SharedString::from(text.to_string()))
        .into_any()
}

/// assistant 头像（#44，原型 2893 的 `.avatar`）：内核不提供头像或头像色，
/// 这里只是一个**固定配色的占位圆**，作用是在消息流里标出「这是 agent 在说话」，
/// 不冒充用户画像，也不随会话变化。
pub(crate) fn assistant_avatar() -> AnyElement {
    div()
        .size(px(20.))
        .flex_shrink_0()
        .mt_1()
        .rounded_full()
        .bg(rgb(BOT_BUBBLE))
        .border_1()
        .border_color(rgb(BORDER))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(9.))
        .text_color(rgb(ACCENT))
        .child("AI")
        .into_any()
}

pub(crate) fn colored_line(label: &str, color: u32) -> AnyElement {
    div()
        .text_xs()
        .text_color(rgb(color))
        .child(SharedString::from(label.to_string()))
        .into_any()
}

pub(crate) fn pre_block(label: &str, text: &str) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .p_2()
        .rounded_md()
        .bg(rgb(BG))
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(ACCENT))
                .child(SharedString::from(label.to_string())),
        )
        .child(
            div()
                .text_xs()
                .whitespace_normal()
                .text_color(rgb(TEXT))
                .child(SharedString::from(text.to_string())),
        )
        .into_any()
}

/// 行内代码（原型 2951 `fmtRich` 的 `<code>`）：浅底描边的小块。
pub(crate) fn inline_code(text: &str) -> AnyElement {
    div()
        .px_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(BG))
        .text_xs()
        .text_color(rgb(ACCENT))
        .child(SharedString::from(text.to_string()))
        .into_any()
}

/// 卡上的来源标签（原型 2905 工具卡的 MCP 来源）。
pub(crate) fn tag(label: &str, color: u32) -> AnyElement {
    div()
        .px_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(color))
        .text_xs()
        .text_color(rgb(color))
        .child(SharedString::from(label.to_string()))
        .into_any()
}
