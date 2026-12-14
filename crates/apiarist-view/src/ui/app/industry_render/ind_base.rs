use crate::ui::*;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

impl ApiaristView {
    pub(super) fn render_ind_base(&self) -> AnyElement {
        let k = &self.ind_contract;
        let mut sections: Vec<AnyElement> = Vec::new();
        for (title, key) in [
            ("内核能力（9 项）", "capabilities"),
            ("行业基座 14 组声明", "groups"),
            ("接入 10 步", "steps"),
        ] {
            let mut lines: Vec<AnyElement> = Vec::new();
            for (i, item) in k[key]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .enumerate()
            {
                lines.push(
                    div()
                        .text_xs()
                        .text_color(rgb(TEXT))
                        .child(SharedString::from(format!(
                            "{}. {}",
                            i + 1,
                            item.as_str().unwrap_or("")
                        )))
                        .into_any(),
                );
            }
            sections.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(PANEL))
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from(title)),
                    )
                    .children(lines)
                    .into_any(),
            );
        }
        div()
            .id("ind-base")
            .debug_selector(|| "ind-base".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_2()
            .overflow_y_scroll()
            .children(sections)
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(k["notice"].as_str().unwrap_or(
                        "声明 ≠ 授权：行业包的权限声明只是意图，逐次由内核裁决。",
                    ))),
            )
            .into_any()
    }
}
