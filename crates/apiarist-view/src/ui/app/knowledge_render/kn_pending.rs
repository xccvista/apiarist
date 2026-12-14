use crate::ui::*;
use gpui_kit::InteractiveElement;

impl ApiaristView {
    pub(super) fn render_kn_pending_rows(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let view = view.clone();
        // 未决列表：与需求链路共用内核查询，点击定位快照并高亮知识卡。
        let mut pending_rows: Vec<AnyElement> = Vec::new();
        for item in &self.kn_pending {
            let card_id = item["id"].as_str().unwrap_or("").to_string();
            let snapshot_id = item["snapshot_id"].as_str().unwrap_or("").to_string();
            let link = item["deepLink"].as_str().unwrap_or("").to_string();
            let seq = item["seq"].as_i64().unwrap_or(0);
            let jump_view = view.clone();
            let decide_view = view.clone();
            let jump_snapshot = snapshot_id.clone();
            let jump_card = card_id.clone();
            let decide_card = card_id.clone();
            let jump_link = link.clone();
            pending_rows.push(
                div()
                    .id(format!("kn-pending-{card_id}"))
                    .debug_selector(|| format!("kn-pending-{card_id}"))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(WARN))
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
                                    .child(SharedString::from(format!(
                                        "seq {seq} · {}",
                                        item["title"].as_str().unwrap_or("")
                                    ))),
                            )
                            .child(div().text_xs().text_color(rgb(WARN)).child(
                                SharedString::from(
                                    item["status"].as_str().unwrap_or("").to_string(),
                                ),
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap_2()
                            .child(
                                div()
                                    .id(format!("kn-jump-{card_id}"))
                                    .debug_selector(|| format!("kn-jump-{card_id}"))
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(rgb(PANEL))
                                    .text_xs()
                                    .text_color(rgb(ACCENT))
                                    .cursor_pointer()
                                    .on_click(move |_, _, cx| {
                                        let snapshot = jump_snapshot.clone();
                                        let card = jump_card.clone();
                                        let link = jump_link.clone();
                                        AppContext::update_entity(cx, &jump_view, |this, cx| {
                                            this.kn_jump_card(
                                                snapshot.clone(),
                                                card.clone(),
                                                link.clone(),
                                                seq,
                                                cx,
                                            );
                                        });
                                    })
                                    .child(SharedString::from("定位快照")),
                            )
                            .child(
                                div()
                                    .id(format!("kn-confirm-{card_id}"))
                                    .debug_selector(|| format!("kn-confirm-{card_id}"))
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .bg(rgb(ACCENT))
                                    .text_xs()
                                    .text_color(rgb(BG))
                                    .cursor_pointer()
                                    .on_click(move |_, _, cx| {
                                        let card = decide_card.clone();
                                        AppContext::update_entity(cx, &decide_view, |this, cx| {
                                            this.kn_decide_card(card.clone(), "finalized", cx);
                                        });
                                    })
                                    .child(SharedString::from("确认定稿")),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(link)),
                    )
                    .into_any(),
            );
        }
        if pending_rows.is_empty() {
            pending_rows.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from("没有待裁定的知识卡"))
                    .into_any(),
            );
        }
        pending_rows
    }
}
