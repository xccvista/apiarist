//! 标题栏与窗口控件。

use crate::*;
use gpui_kit::component::{Icon, IconName, Sizable};
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use gpui_kit::*;

use std::rc::Rc;

use super::*;

/// 把拖动手势交给合成器（Wayland `xdg_toplevel.move` / X11 `_NET_WM_MOVERESIZE`）。
///
/// 测试平台没实现窗口移动，调用会 `panic!("not implemented")`；无头用例只验证
/// 「按下 → 重绘 → 按住移动」这条状态机，所以这里在测试构建下退化成空操作。
pub(crate) fn begin_window_move(window: &mut Window) {
    #[cfg(not(test))]
    window.start_window_move();
    #[cfg(test)]
    let _ = window;
}

pub(crate) struct TitleStatus<'a> {
    pub text: &'a str,
    pub notice: Option<&'a str>,
    pub compact: bool,
}

/// 标题栏：品牌 / 内核状态胶囊 / 行业·项目胶囊 / 运行状态提示 / 窗口按钮。
///
/// `on_project` 是「点项目胶囊」的回调（打开切换项目弹窗）。用普通闭包而不是
/// `Entity<ApiaristView>`，与 [`rail`] 一致，便于无头测试替换宿主。
pub fn titlebar(
    connected: bool,
    state: TitleStatus<'_>,
    project: Option<ProjectCapsule<'_>>,
    maximized: bool,
    drag: &DragArmed,
    on_project: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let TitleStatus {
        text: status,
        notice,
        compact,
    } = state;
    let on_project: ShellActionCb = Rc::new(on_project);
    let state_color = if connected { OK } else { DANGER };
    // 拖动要等指针真正移动后才交给合成器：若按下就 start_window_move，
    // Wayland 会立刻进入移动 grab，双击的第二次按下收不到，双击最大化失效。
    let drag_down = drag.clone();
    let drag_up = drag.clone();
    let drag_move = drag.clone();
    let drag_out = drag.clone();
    div()
        .id("titlebar")
        .debug_selector(|| "titlebar".to_string())
        .test_support()
        .flex()
        .items_center()
        .gap_3()
        .h(px(TITLEBAR_H))
        .flex_shrink_0()
        .px_3()
        .border_b_1()
        .border_color(rgb(BORDER))
        .bg(rgb(PANEL))
        .overflow_x_hidden()
        // 自绘标题栏：Wayland 下没有系统标题栏可拖，必须由应用把拖动手势转成窗口移动；
        // 双击（第二次按下 click_count == 2）切换最大化/还原，与桌面习惯一致。
        .on_mouse_down(MouseButton::Left, move |event, window, _| {
            if event.click_count == 2 {
                drag_down.set(false);
                window.zoom_window();
            } else {
                drag_down.set(true);
            }
        })
        .on_mouse_up(MouseButton::Left, move |_, _, _| drag_up.set(false))
        .on_mouse_down_out(move |_, _, _| drag_out.set(false))
        .on_mouse_move(move |event, window, _| {
            // 必须是「按住左键移动」：松手事件可能收不到（指针移出窗口后松开），
            // 待命标志会滞留，下一次空手划过标题栏就会把窗口拽走。
            if event.dragging() && drag_move.replace(false) {
                begin_window_move(window);
            }
        })
        .children((!compact).then(|| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .flex_shrink_0()
                .child(
                    div()
                        .text_lg()
                        .font_weight(FontWeight::BOLD)
                        .text_color(rgb(TEXT))
                        .child("apiarist"),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child("个人 Agent 工作台"),
                )
        }))
        .children((!compact).then(|| kernel_pill(connected)))
        .child(project_pill(project, on_project))
        .child(div().flex_1().min_w(px(0.)))
        .children((!compact).then(|| {
            div()
                .text_xs()
                .text_color(rgb(state_color))
                .whitespace_nowrap()
                .text_ellipsis()
                .min_w(px(0.))
                .child(SharedString::from(status.to_string()))
        }))
        .child(
            div()
                .text_xs()
                .text_color(rgb(ACCENT))
                .min_w(px(0.))
                .whitespace_nowrap()
                .text_ellipsis()
                .child(SharedString::from(notice.unwrap_or_default().to_string())),
        )
        .child(window_controls(maximized))
        .into_any()
}

/// 窗口按钮：最小化 / 最大化或还原 / 关闭。
///
/// 自绘标题栏必须自己提供这三项；否则窗口只能拖动、无法最小化或关闭。
pub(crate) fn window_controls(maximized: bool) -> AnyElement {
    div()
        .flex()
        .items_center()
        .h_full()
        .flex_shrink_0()
        .child(window_button(
            "win-min",
            IconName::WindowMinimize,
            false,
            |window, _| window.minimize_window(),
        ))
        .child(window_button(
            "win-max",
            if maximized {
                IconName::WindowRestore
            } else {
                IconName::WindowMaximize
            },
            false,
            |window, _| window.zoom_window(),
        ))
        .child(window_button(
            "win-close",
            IconName::WindowClose,
            true,
            |window, _| window.remove_window(),
        ))
        .into_any()
}

pub(crate) fn window_button(
    id: &'static str,
    icon: IconName,
    danger: bool,
    action: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .id(id)
        .debug_selector(|| id.to_string())
        .flex()
        .w(px(36.))
        .h_full()
        .flex_shrink_0()
        .justify_center()
        .items_center()
        .cursor_pointer()
        .text_color(rgb(MUTED))
        .hover(move |style| {
            if danger {
                style.bg(rgb(DANGER)).text_color(rgb(0xFFFFFF))
            } else {
                style.bg(rgb(USER_BUBBLE)).text_color(rgb(TEXT))
            }
        })
        // 阻止冒泡到标题栏的拖动处理，否则按下按钮也会触发窗口移动。
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            action(window, cx);
        })
        .child(Icon::new(icon).small())
        .into_any()
}

pub(crate) fn kernel_pill(connected: bool) -> AnyElement {
    div()
        .flex()
        .items_center()
        .gap_1()
        .flex_shrink_0()
        .px_2()
        .py_1()
        .rounded_full()
        .border_1()
        .border_color(rgb(BORDER))
        .bg(rgb(BG))
        .child(dot(if connected { OK } else { DANGER }))
        .child(
            div()
                .text_xs()
                .text_color(rgb(if connected { TEXT } else { DANGER }))
                .child(if connected {
                    "内核运行中"
                } else {
                    "内核停机"
                }),
        )
        .into_any()
}
