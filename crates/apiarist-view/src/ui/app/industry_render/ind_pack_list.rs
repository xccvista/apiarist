use crate::ui::*;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::Value;

impl ApiaristView {
    pub(super) fn render_ind_pack_card(
        &self,
        view: &Entity<Self>,
        p: &Value,
        active_pack: Option<&str>,
    ) -> AnyElement {
        let view = view.clone();
        let id = p["id"].as_str().unwrap_or("").to_string();
        let _deleted = p["deleted"].as_bool().unwrap_or(false);
        let selected = self.ind_selected_pack.as_deref() == Some(id.as_str());
        let draft_rev = p["draft_rev"].as_i64();
        let bound_here = active_pack == Some(id.as_str());
        let project_count = p["project_count"].as_i64().unwrap_or(0);
        let pv = view.clone();
        let sid = id.clone();
        let actions = self.render_ind_pack_actions(&view, p, active_pack);
        let mut badges: Vec<AnyElement> = Vec::new();
        if let Some(rev) = draft_rev {
            badges.push(
                div()
                    .px_1()
                    .rounded_sm()
                    .bg(rgb(WARN))
                    .text_xs()
                    .text_color(rgb(BG))
                    .child(SharedString::from(format!("草稿 rev {rev}")))
                    .into_any(),
            );
        }
        if bound_here {
            badges.push(
                div()
                    .px_1()
                    .rounded_sm()
                    .bg(rgb(ACCENT))
                    .text_xs()
                    .text_color(rgb(BG))
                    .child(SharedString::from("当前项目"))
                    .into_any(),
            );
        }
        let card = div()
            .id(format!("ind-pack-{id}"))
            .debug_selector(|| format!("ind-pack-{id}"))
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(if selected { ACCENT } else { BORDER }))
            .bg(rgb(if selected { USER_BUBBLE } else { PANEL }))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                AppContext::update_entity(cx, &pv, |this, cx| {
                    this.select_ind_pack(sid.clone(), cx);
                });
            })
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
                            .child(SharedString::from(p["name"].as_str().unwrap_or(""))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(format!(
                                "{} · v{} · {}",
                                p["id"].as_str().unwrap_or(""),
                                p["version"].as_str().unwrap_or(""),
                                p["industry"].as_str().unwrap_or("通用"),
                            ))),
                    )
                    .children(badges),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(format!(
                        "rev {} · digest {} · 项目 {}",
                        p["rev"].as_i64().unwrap_or(0),
                        p["digest"]
                            .as_str()
                            .map(|d| d.chars().take(12).collect::<String>())
                            .unwrap_or_default(),
                        project_count,
                    ))),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_1()
                    .children(actions),
            );
        card.into_any()
    }

    pub(super) fn render_ind_packs(
        &self,
        view: &Entity<Self>,
        active_pack: Option<&str>,
    ) -> AnyElement {
        let view = view.clone();
        let draft_count = self
            .ind_packs
            .iter()
            .filter(|p| p["draft_rev"].as_i64().is_some())
            .count();
        let mut cards: Vec<AnyElement> = Vec::new();
        let mut deleted_cards: Vec<AnyElement> = Vec::new();
        for p in &self.ind_packs {
            let card = self.render_ind_pack_card(&view, p, active_pack);
            if p["deleted"].as_bool().unwrap_or(false) {
                deleted_cards.push(card);
            } else {
                cards.push(card);
            }
        }
        let editor = self.render_ind_pack_editor(&view);
        let detail = self.render_ind_pack_detail(editor);
        div()
                .id("ind-packs")
                                .debug_selector(|| "ind-packs".to_string())
                .flex()
                .flex_row()
                .flex_1()
                .min_h(px(0.))
                .gap_3()
                .child(
                    div()
                        .id("ind-pack-list")
                                            .debug_selector(|| "ind-pack-list".to_string())
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_w(px(0.))
                        .gap_2()
                        .overflow_y_scroll()
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(SharedString::from(format!(
                                    "编辑先生成草稿 · 发布 rev+1 · 删除为软删除 · 导入先校验 schema｜{} 个包有草稿待发布",
                                    draft_count
                                ))),
                        )
                        .children(cards)
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(SharedString::from(
                                    "已删除（软删除；绑定中的包需先解绑）",
                                )),
                        )
                        .children(deleted_cards),
                )
                .child(detail)
                .into_any()
    }
}
