//! 项目胶囊与状态点。

use crate::*;
use gpui_kit::*;

use super::*;

/// 行业 · 项目胶囊：点击打开「切换项目」弹窗。
///
/// 按下时 `stop_propagation`：标题栏在鼠标按下时会把拖动置为待命，胶囊是按钮不是
/// 拖动区，不拦住的话在胶囊上按下再移动就会把窗口拖走。
pub(crate) fn project_pill(
    project: Option<ProjectCapsule<'_>>,
    on_click: ShellActionCb,
) -> AnyElement {
    let (label, bound) = match project {
        Some(p) => {
            // A7：未绑行业包就直说，不要编造一个不存在的包名（会让人以为契约已生效）。
            let industry = p.industry.unwrap_or("未绑定行业包");
            let label = match p.industry_rev {
                Some(rev) => format!("{industry} · {} · rev {rev}", p.name),
                None => format!("{industry} · {}", p.name),
            };
            (label, true)
        }
        None => ("未选择项目".to_string(), false),
    };
    let mut pill = div()
        .id("project-pill")
        .debug_selector(|| "project-pill".to_string())
        .flex()
        .items_center()
        .gap_1()
        .min_w(px(96.))
        .px_2()
        .py_1()
        .rounded_full()
        .border_1()
        .cursor_pointer()
        .hover(|s| s.bg(rgb(BG)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| on_click(window, cx));
    if !bound {
        pill = pill.border_dashed();
    }
    pill.border_color(rgb(if bound { BORDER } else { MUTED }))
        .bg(rgb(BG))
        .child(div().text_xs().text_color(rgb(MUTED)).child("行业 · 项目"))
        .child(
            div()
                .text_xs()
                .min_w(px(0.))
                .whitespace_nowrap()
                .text_ellipsis()
                .text_color(rgb(TEXT))
                .child(SharedString::from(label)),
        )
        .into_any()
}

pub(crate) fn dot(color: u32) -> AnyElement {
    div()
        .w(px(7.))
        .h(px(7.))
        .rounded_full()
        .bg(rgb(color))
        .flex_shrink_0()
        .into_any()
}
