//! 非会话视图的占位页。

use crate::*;
use gpui_kit::*;

/// 非会话视图的统一占位页：标题 + 一句说明，绝不留空白。
pub fn placeholder(v: super::View) -> AnyElement {
    div()
        .id(format!("view-{}", v.key()))
        .debug_selector(move || format!("view-{}", v.key()))
        .test_support()
        .aria_label(v.label())
        .flex()
        .flex_col()
        .flex_1()
        .min_w(px(0.))
        .min_h(px(0.))
        .items_center()
        .justify_center()
        .gap_2()
        .p_6()
        .bg(rgb(BG))
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::BOLD)
                .text_color(rgb(TEXT))
                .child(v.label()),
        )
        .child(
            div()
                .text_sm()
                .text_color(rgb(MUTED))
                .child("该视图将在后续批次实现"),
        )
        .into_any()
}
