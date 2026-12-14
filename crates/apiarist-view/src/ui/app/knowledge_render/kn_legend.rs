use crate::ui::*;

impl ApiaristView {
    /// 四概念图例：讲清源文档 / 快照 / 知识卡 / 撤销之间的关系（原型 .kp-legend）。
    pub(super) fn render_kn_legend(&self) -> AnyElement {
        let sep = || {
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(SharedString::from(" · "))
                .into_any()
        };
        div()
            .flex()
            .flex_row()
            .flex_wrap()
            .items_center()
            .gap_2()
            .text_xs()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(TEXT))
                    .child(SharedString::from("四个概念，一眼分清：")),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(div().w(px(8.)).h(px(8.)).rounded_sm().bg(rgb(ACCENT)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from("源文档 = 可编辑输入")),
                    ),
            )
            .child(sep())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(div().w(px(8.)).h(px(8.)).rounded_sm().bg(rgb(OK)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from("派生快照 = 只读定稿（可撤销）")),
                    ),
            )
            .child(sep())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(div().w(px(8.)).h(px(8.)).rounded_sm().bg(rgb(WARN)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from("知识卡 = 快照内的 claim 状态")),
                    ),
            )
            .child(sep())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .child(div().w(px(8.)).h(px(8.)).rounded_sm().bg(rgb(DANGER)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from("撤销 ≠ 删除（撤销是留痕，不是抹掉）")),
                    ),
            )
            .into_any()
    }
}
