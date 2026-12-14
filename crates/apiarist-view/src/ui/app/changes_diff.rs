//! 变更差异面板渲染。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::*;

impl ApiaristView {
    /// 改动详情 diff：按行前缀着色；选中文件后展示。
    pub(crate) fn render_changes_diff(&self) -> AnyElement {
        let Some(detail) = &self.changes_detail else {
            return div().into_any();
        };
        let path = detail.get("path").and_then(|p| p.as_str()).unwrap_or("?");
        let kind = detail.get("kind").and_then(|k| k.as_str()).unwrap_or("?");
        let truncated = detail
            .get("truncated")
            .and_then(|t| t.as_bool())
            .unwrap_or(false);
        let diff = detail.get("diff").and_then(|d| d.as_str()).unwrap_or("");
        let mut header = div()
            .flex()
            .flex_row()
            .gap_2()
            .text_xs()
            .text_color(rgb(MUTED));
        header = header
            .child(SharedString::from(path.to_string()))
            .child(SharedString::from(kind.to_string()));
        if truncated {
            header = header.child(SharedString::from("（文件过大，仅展示元数据）"));
        }
        let mut body = div().flex().flex_col().text_xs();
        for line in diff.lines() {
            let color = if line.starts_with('+') {
                rgb(0x2da44e)
            } else if line.starts_with('-') {
                rgb(0xd1242f)
            } else {
                rgb(MUTED)
            };
            body = body.child(
                div()
                    .text_xs()
                    .text_color(color)
                    .child(SharedString::from(line.to_string())),
            );
        }
        div()
            .id("changes-diff-scroll")
            .debug_selector(|| "changes-diff-scroll".to_string())
            .flex()
            .flex_col()
            .max_h(px(420.))
            .overflow_y_scroll()
            .border_1()
            .border_color(rgb(BORDER))
            .rounded_md()
            .p_2()
            .child(header)
            .child(body)
            .into_any()
    }
}
