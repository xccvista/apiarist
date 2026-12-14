use crate::ui::*;
use crate::*;
use gpui_kit::InteractiveElement;

impl ApiaristView {
    pub(super) fn render_kn_card_rows(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let view = view.clone();
        let mut card_rows: Vec<AnyElement> = Vec::new();
        if let Some(detail) = &self.kn_detail {
            for card in detail["cards"].as_array().cloned().unwrap_or_default() {
                let card_id = card["id"].as_str().unwrap_or("").to_string();
                let focused = self.kn_focus_card.as_deref() == Some(card_id.as_str());
                let link = card["deepLink"].as_str().unwrap_or("").to_string();
                let copy_view = view.clone();
                let status = card["status"].as_str().unwrap_or("").to_string();
                let finalized = status == "finalized";

                // 溯源行：provenance 必须是对象且 source 非空才渲染；
                // seq 缺失时只出「来源 <source>」，第二段措辞随 status 变化。
                let provenance_line: Option<String> = card
                    .get("provenance")
                    .and_then(|p| p.as_object())
                    .and_then(|prov| {
                        let source = prov
                            .get("source")
                            .and_then(|s| s.as_str())
                            .filter(|s| !s.is_empty())?;
                        let mut parts: Vec<String> = vec![format!("来源 {source}")];
                        if let Some(seq) = prov.get("seq").and_then(|v| v.as_i64()) {
                            parts.push(if finalized {
                                format!("已随 seq {seq} 定稿")
                            } else {
                                "尚未裁定，不进入确认结论".to_string()
                            });
                        }
                        Some(parts.join(" · "))
                    });

                let mut header_children: Vec<AnyElement> = Vec::new();
                if !card_id.is_empty() {
                    header_children.push(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(card_id.clone()))
                            .into_any(),
                    );
                }
                header_children.push(
                    div()
                        .text_sm()
                        .text_color(rgb(TEXT))
                        .child(SharedString::from(
                            card["title"].as_str().unwrap_or("").to_string(),
                        ))
                        .into_any(),
                );
                header_children.push(
                    div()
                        .text_xs()
                        .text_color(rgb(if finalized { OK } else { WARN }))
                        .child(SharedString::from(status))
                        .into_any(),
                );
                header_children.push(div().flex_1().into_any());
                header_children.push(
                    div()
                        .id(format!("kn-copy-{card_id}"))
                        .debug_selector(|| format!("kn-copy-{card_id}"))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(PANEL))
                        .text_xs()
                        .text_color(rgb(ACCENT))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            let link = link.clone();
                            AppContext::update_entity(cx, &copy_view, |this, cx| {
                                this.copy_to_clipboard(link.clone(), cx);
                            });
                        })
                        .child(SharedString::from("复制深链"))
                        .into_any(),
                );

                let mut card_children: Vec<AnyElement> = Vec::new();
                card_children.push(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .children(header_children)
                        .into_any(),
                );
                if let Some(line) = provenance_line {
                    card_children.push(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(line))
                            .into_any(),
                    );
                }
                card_children.push(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(clip(
                            card["body"].as_str().unwrap_or(""),
                            180,
                        )))
                        .into_any(),
                );

                card_rows.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(if focused { ACCENT } else { BORDER }))
                        .children(card_children)
                        .into_any(),
                );
            }
        }
        if card_rows.is_empty() {
            // 空态分两支：没有生效（锁定）快照时指路「锁定派生」；
            // 已有锁定快照但快照内无卡时指路「新建知识卡」。
            let locked_count = self.kn_summary["locked_count"].as_i64().unwrap_or(0);
            let empty_text = if locked_count > 0 {
                "当前生效快照里没有知识卡，用「新建知识卡」追加。"
            } else {
                "还没有生效快照：先在源文档上点「锁定派生」，派生出的快照里才会有知识卡。"
            };
            card_rows.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(empty_text))
                    .into_any(),
            );
        }
        card_rows
    }
}
