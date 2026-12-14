//! 能力面板渲染：本文件是模块根，负责组合 `cap_*` 区块。

mod cap_detail;

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::*;
use crate::*;

impl ApiaristView {
    pub(crate) fn render_capabilities(
        &mut self,
        view: &Entity<Self>,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = view.clone();
        let chips = self.cap_filter_chips(&view);
        let cards = self.cap_cards(&view);
        let detail = self.cap_detail(&view);
        let contributions = self.cap_contributions_text();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .p_4()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_lg()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from("能力中心")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(
                            "声明 ≠ 授权 · 授权 ≠ 隔离；插件 / Skill 不获得写句柄；新能力默认停用",
                        )),
                    ),
            )
            .child(div().flex().flex_row().flex_wrap().gap_1().children(chips))
            .child(
                div()
                    .id("cap-contributions")
                    .debug_selector(|| "cap-contributions".to_string())
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(contributions)),
            )
            .child(
                div()
                    .id("cap-body")
                    .debug_selector(|| "cap-body".to_string())
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h(px(0.))
                    .gap_3()
                    .child(
                        div()
                            .id("cap-list")
                            .debug_selector(|| "cap-list".to_string())
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .gap_2()
                            .overflow_y_scroll()
                            .children(cards),
                    )
                    .child(detail),
            )
            .into_any()
    }

    #[rustfmt::skip]
    fn cap_filter_chips(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let mut chips: Vec<AnyElement> = Vec::new();
        let filters: [(&'static str, &'static str); 3] =
            [("all", "全部"), ("plugin", "插件"), ("skill", "Skill")];
        for (key, label) in filters {
            let active = self.cap_filter == key;
            let fv = view.clone();
            chips.push(
                div().id(format!("cap-filter-{key}")) .debug_selector(|| format!("cap-filter-{key}")).px_2().py_1().rounded_full()
                    .border_1().border_color(rgb(if active { ACCENT } else { BORDER }))
                    .bg(rgb(if active { USER_BUBBLE } else { BG })).text_xs()
                    .text_color(rgb(if active { ACCENT } else { MUTED })).cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &fv, |this, cx| {
                            this.set_cap_filter(key, cx);
                        });
                    })
                    .child(SharedString::from(label)).into_any(),
            );
        }
        if !self.caps.iter().any(is_mcp_cap) {
            chips.push(
                div().text_xs().text_color(rgb(MUTED))
                    .child(SharedString::from("MCP 账本未接入能力列表")).into_any(),
            );
        }
        chips
    }

    #[rustfmt::skip]
    fn cap_cards(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let mut cards: Vec<AnyElement> = Vec::new();
        for cap in &self.caps {
            let kind = cap["kind"].as_str().unwrap_or("").to_string();
            let id = cap["id"].as_str().unwrap_or("").to_string();
            let enabled = cap["enabled"].as_bool().unwrap_or(false);
            let selected = self.cap_selected.as_ref()
                .is_some_and(|(k, i)| k == &kind && i == &id);
            let dv = view.clone();
            let (dk, di) = (kind.clone(), id.clone());
            let tv = view.clone();
            let (tk, ti) = (kind.clone(), id.clone());
            let toggle_label = if enabled { "停用" } else { "启用" };
            let mcp = is_mcp_cap(cap);
            cards.push(
                div().flex().flex_row().items_center().gap_2()
                    .child(
                        div().text_xs().text_color(rgb(if mcp { DANGER } else { MUTED }))
                            .child(SharedString::from(if mcp {
                                "高风险：独立进程 · 调用经门控与审计"
                            } else {
                                ""
                            })),
                    )
                    .into_any(),
            );
            cards.push(
                div().id(format!("cap-{kind}-{id}")) .debug_selector(|| format!("cap-{kind}-{id}")).flex().flex_col().gap_1().p_3()
                    .rounded_md().border_1()
                    .border_color(rgb(if selected { ACCENT } else { BORDER }))
                    .bg(rgb(if selected { USER_BUBBLE } else { PANEL }))
                    .child(
                        div().flex().flex_row().items_center().gap_2()
                            .child(
                                div().px_1().rounded_sm()
                                    .bg(rgb(if kind == "plugin" { ACCENT } else { OK }))
                                    .text_xs().text_color(rgb(BG))
                                    .child(SharedString::from(kind.clone())),
                            )
                            .child(
                                div().text_sm().text_color(rgb(TEXT)).child(SharedString::from(
                                    cap["name"].as_str().unwrap_or(""),
                                )),
                            )
                            .child(div().text_xs().text_color(rgb(MUTED)).child(
                                SharedString::from(format!(
                                    "{} · v{} · {} · {}",
                                    cap["id"].as_str().unwrap_or(""),
                                    cap["version"].as_str().unwrap_or("—"),
                                    cap["source"].as_str().unwrap_or(""),
                                    if enabled { "已启用" } else { "已停用" },
                                )),
                            )),
                    )
                    .child(
                        div().text_xs().text_color(rgb(MUTED)).child(SharedString::from(format!(
                            "{} · 触发词 {} · 激活 {} 次",
                            cap["description"].as_str().unwrap_or("（无描述）"),
                            cap["triggers"].as_array()
                                .map(|a| a.iter().filter_map(|v| v.as_str())
                                    .collect::<Vec<_>>().join(", "))
                                .unwrap_or_default(),
                            cap["activation_count"].as_i64().unwrap_or(0),
                        ))),
                    )
                    .child(
                        div().flex().flex_row().gap_1()
                            .child(
                                div().id(format!("cap-toggle-{kind}-{id}")) .debug_selector(|| format!("cap-toggle-{kind}-{id}")).px_2().py_1()
                                    .rounded_md().border_1().border_color(rgb(BORDER))
                                    .text_xs()
                                    .text_color(rgb(if enabled { MUTED } else { ACCENT }))
                                    .cursor_pointer()
                                    .on_click(move |_, _, cx| {
                                        let (tk, ti) = (tk.clone(), ti.clone());
                                        AppContext::update_entity(cx, &tv, |this, cx| {
                                            this.cap_toggle(tk.clone(), ti.clone(), !enabled, cx);
                                        });
                                    })
                                    .child(SharedString::from(toggle_label)),
                            )
                            .child(
                                div().id(format!("cap-detail-{kind}-{id}")) .debug_selector(|| format!("cap-detail-{kind}-{id}")).px_2().py_1()
                                    .rounded_md().border_1().border_color(rgb(BORDER))
                                    .text_xs().text_color(rgb(TEXT)).cursor_pointer()
                                    .on_click(move |_, _, cx| {
                                        let (dk, di) = (dk.clone(), di.clone());
                                        AppContext::update_entity(cx, &dv, |this, cx| {
                                            this.select_capability(
                                                dk.clone(), di.clone(), false, cx,
                                            );
                                        });
                                    })
                                    .child(SharedString::from("详情")),
                            ),
                    )
                    .into_any(),
            );
        }
        if cards.is_empty() {
            cards.push(
                div().text_sm().text_color(rgb(MUTED)).child(SharedString::from(
                    "还没有登记插件 / Skill；社区能力默认停用，需显式校验后启用",
                )).into_any(),
            );
        }
        cards
    }

    #[rustfmt::skip]
    fn cap_contributions_text(&self) -> String {
        let commands = self.cap_contributions["commands"].as_array().cloned().unwrap_or_default();
        let views = self.cap_contributions["views"].as_array().cloned().unwrap_or_default();
        let problems = self.cap_contributions["problems"].as_array().map(|a| a.len()).unwrap_or(0);
        let slugs = commands.iter().filter_map(|c| c["slug"].as_str())
            .map(|s| format!("/{s}")).collect::<Vec<_>>().join(" ");
        format!("运行时装配：命令 {} · 视图 {} · 装配告警 {}{}",
            commands.len(), views.len(), problems,
            if slugs.is_empty() { String::new() } else { format!(" · {slugs}") })
    }
}
