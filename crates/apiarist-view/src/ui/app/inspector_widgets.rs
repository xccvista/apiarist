//! 检查器各页共用的小部件（区块标题与空态提示）。

use crate::ui::*;

/// 检查器区块标题（小号强调色粗体）。
pub(crate) fn section(text: &str) -> AnyElement {
    div()
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(ACCENT))
        .child(SharedString::from(text.to_string()))
        .into_any()
}

/// 检查器空态 / 占位提示（小号弱化色）。
pub(crate) fn empty(text: &str) -> AnyElement {
    div()
        .text_xs()
        .text_color(rgb(MUTED))
        .child(SharedString::from(text.to_string()))
        .into_any()
}
