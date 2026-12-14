use crate::ui::*;
use crate::*;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::Value;

impl ApiaristView {
    pub(super) fn render_ind_chain_segments(
        &self,
        view: &Entity<Self>,
        projection: Option<&Value>,
    ) -> Vec<AnyElement> {
        let view = view.clone();
        let mut segments: Vec<AnyElement> = Vec::new();
        if let Some(p) = projection {
            for seg in chain_segment_lines(p) {
                let color = chain_status_color(&seg.status);
                // EVIDENCE 段徽章：done→绿色「证据通过」，warn→黄色「待补证据」，empty 不显示。
                let evidence_badge: Option<(&'static str, u32)> = if seg.id == "evidence" {
                    match seg.status.as_str() {
                        "done" => Some(("证据通过", 0x1a7f37)),
                        "warn" => Some(("待补证据", WARN)),
                        _ => None,
                    }
                } else {
                    None
                };
                let mut item_rows: Vec<AnyElement> = Vec::new();
                for item in &seg.items {
                    let item_color = if item.missing { WARN } else { MUTED };
                    let prefix = if item.missing {
                        "失效引用"
                    } else {
                        item.status.as_str()
                    };
                    item_rows.push(
                        div()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .gap_2()
                            .child(div().text_xs().text_color(rgb(item_color)).child(
                                SharedString::from(format!(
                                    "{} · {} · {}",
                                    item.requirement_key, item.kind, item.label
                                )),
                            ))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(item_color))
                                    .child(SharedString::from(prefix.to_string())),
                            )
                            .into_any(),
                    );
                }
                let v = view.clone();
                let target = chain_segment_view(&seg.id);
                segments.push(
                    div()
                        .id(format!("ind-chain-seg-{}", seg.id))
                        .debug_selector(|| format!("ind-chain-seg-{}", seg.id))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &v, |this, cx| {
                                this.set_view(target, cx);
                                cx.notify();
                            });
                        })
                        .px_3()
                        .py_2()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(BORDER))
                        .bg(rgb(PANEL))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .justify_between()
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .child(
                                            div()
                                                .text_sm()
                                                .text_color(rgb(TEXT))
                                                .child(SharedString::from(seg.name)),
                                        )
                                        .children(evidence_badge.map(|(label, bcolor)| {
                                            div()
                                                .px_2()
                                                .py_1()
                                                .rounded_md()
                                                .border_1()
                                                .border_color(rgb(bcolor))
                                                .text_xs()
                                                .text_color(rgb(bcolor))
                                                .child(SharedString::from(label))
                                                .into_any()
                                        })),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(rgb(color))
                                        .child(SharedString::from(seg.status)),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(SharedString::from(seg.summary)),
                        )
                        .children(item_rows)
                        .into_any(),
                );
            }
        }
        segments
    }
}
