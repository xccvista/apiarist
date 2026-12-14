//! 左侧视图导航 rail。

use crate::*;
use gpui_kit::component::{Icon, Sizable};
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use gpui_kit::*;

use std::rc::Rc;

use super::*;

/// 左侧 rail：分组入口 + 底部设置 + 内核状态点。
///
/// `needs_input` 是待确认会话数，显示在「会话」入口上的琥珀徽标（需求 §4.1 / §5.4）；
/// `inbox_pending` / `orch_running` 同理挂在「收件箱」与「编排」入口上。
/// 选中回调用普通闭包而不是 `Entity<ApiaristView>`，便于无头 UI 测试替换宿主。
pub fn rail(
    current: super::View,
    connected: bool,
    needs_input: usize,
    inbox_pending: usize,
    orch_running: usize,
    on_select: impl Fn(super::View, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let on_select: RailSelectCb = Rc::new(on_select);
    let mut items: Vec<AnyElement> = Vec::new();
    for (group, views) in GROUPS {
        items.push(section_label(group));
        for &v in views {
            let badge = if v == super::View::Sessions && needs_input > 0 {
                Some(needs_input)
            } else if v == super::View::Inbox && inbox_pending > 0 {
                Some(inbox_pending)
            } else if v == super::View::Orchestration && orch_running > 0 {
                Some(orch_running)
            } else {
                None
            };
            items.push(rail_button(&on_select, v, v == current, badge));
        }
    }

    div()
        .flex()
        .flex_col()
        .items_center()
        .w(px(RAIL_W))
        .flex_shrink_0()
        .h_full()
        .border_r_1()
        .border_color(rgb(BORDER))
        .bg(rgb(PANEL))
        .child(
            div()
                .id("rail-scroll")
                .debug_selector(|| "rail-scroll".to_string())
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .w_full()
                .flex_1()
                .min_h(px(0.))
                .py_2()
                .overflow_y_scroll()
                .children(items),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .w_full()
                .py_2()
                .border_t_1()
                .border_color(rgb(BORDER))
                .child(rail_button(
                    &on_select,
                    super::View::Settings,
                    current == super::View::Settings,
                    None,
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap_1()
                        .child(dot(if connected { OK } else { DANGER }))
                        .child(div().text_xs().text_color(rgb(MUTED)).child(if connected {
                            "内核"
                        } else {
                            "停机"
                        })),
                ),
        )
        .into_any()
}

pub(crate) fn section_label(text: &str) -> AnyElement {
    div()
        .flex()
        .justify_center()
        .w(px(52.))
        .pt_2()
        .pb_1()
        .text_xs()
        .text_color(rgb(MUTED))
        .child(SharedString::from(text.to_string()))
        .into_any()
}

pub(crate) fn rail_button(
    on_select: &RailSelectCb,
    v: super::View,
    active: bool,
    badge: Option<usize>,
) -> AnyElement {
    let cb = on_select.clone();
    // 图标而不是文字缩写：rail 是纯图形入口，文字放在下方标签里。
    let mut glyph_row = div().flex().flex_row().items_center().gap_1().child(
        Icon::default()
            .path(v.icon_path())
            .with_size(px(18.))
            .text_color(rgb(if active { ACCENT } else { MUTED })),
    );
    if let Some(n) = badge {
        glyph_row = glyph_row.child(rail_badge(v, n));
    }
    div()
        .id(format!("rail-{}", v.key()))
        .debug_selector(move || format!("rail-{}", v.key()))
        .test_support()
        .aria_label(v.label())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_1()
        .w(px(56.))
        .h(px(48.))
        .flex_shrink_0()
        .rounded_md()
        // 选中态：焦糖色左侧条 + 浅色背景（需求 §5.4）
        .border_l_3()
        .border_color(rgb(if active { ACCENT } else { PANEL }))
        .bg(rgb(if active { USER_BUBBLE } else { PANEL }))
        .cursor_pointer()
        .hover(move |style| style.bg(rgb(if active { USER_BUBBLE } else { BORDER })))
        .on_click(move |_, window, cx| cb(v, window, cx))
        .child(glyph_row)
        .child(
            div()
                .text_xs()
                .whitespace_nowrap()
                .text_color(rgb(if active { ACCENT } else { MUTED }))
                .child(v.label()),
        )
        .into_any()
}

/// 琥珀色计数徽标（待确认会话数）；99 以上显示 99+，避免撑破 rail。
pub(crate) fn rail_badge(v: super::View, n: usize) -> AnyElement {
    let text = if n > 99 {
        "99+".to_string()
    } else {
        n.to_string()
    };
    div()
        .id(format!("rail-badge-{}", v.key()))
        .debug_selector(move || format!("rail-badge-{}", v.key()))
        .px_1()
        .rounded_full()
        .bg(rgb(0xffe2a8))
        .text_xs()
        .text_color(rgb(0x8a4b00))
        .child(SharedString::from(text))
        .into_any()
}
