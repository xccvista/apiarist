//! 贡献视图与会话标签页渲染。

use apiarist_core::capability::ViewContribution;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::*;
use crate::*;

impl ApiaristView {
    /// 把 RPC 返回的 `views` 按视图描述契约 v1 反序列化。
    ///
    /// 契约帧非法时视为「无贡献」，不阻断页面渲染；契约定义在
    /// `apiarist_core::capability::ViewContribution`，渲染侧不再直接读 JSON 键。
    pub(crate) fn contributed_views(&self) -> Vec<ViewContribution> {
        self.cap_contributions
            .get("views")
            .cloned()
            .and_then(|v| serde_json::from_value::<Vec<ViewContribution>>(v).ok())
            .unwrap_or_default()
    }

    /// 插件视图贡献点：按稳定插槽取已装配视图，渲染为只读卡片（标题 + 正文 + 条目）。
    ///
    /// 只展示契约里的纯文本字段，不执行脚本、不提供可点击动作；
    /// 能力停用后 `cap_contributions` 即刻清空，下一次渲染即消失（FR-CAP-03）。
    pub(crate) fn render_contributed_views(&self, slot: &str) -> Option<AnyElement> {
        let views = self.contributed_views();
        let mut cards: Vec<AnyElement> = Vec::new();
        for v in views_for_slot(&views, slot) {
            let title = if v.title.trim().is_empty() {
                v.view.as_str()
            } else {
                v.title.as_str()
            };
            let mut card = div()
                .id(format!("plugin-view-{slot}-{}-{}", v.capability_id, v.view))
                .debug_selector(|| format!("plugin-view-{slot}-{}-{}", v.capability_id, v.view))
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(BORDER))
                .bg(rgb(BG))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .px_1()
                                .rounded_sm()
                                .bg(rgb(ACCENT))
                                .text_xs()
                                .text_color(rgb(BG))
                                .child("插件"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(rgb(TEXT))
                                .child(SharedString::from(title.to_string())),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(format!("来自 {}", v.capability_id))),
                );
            if let Some(content) = v.content.as_deref().filter(|c| !c.trim().is_empty()) {
                card = card.child(
                    div()
                        .text_xs()
                        .text_color(rgb(TEXT))
                        .child(SharedString::from(content.to_string())),
                );
            }
            for text in &v.items {
                card = card.child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(format!("· {text}"))),
                );
            }
            cards.push(card.into_any());
        }
        if cards.is_empty() {
            None
        } else {
            Some(div().flex().flex_col().gap_2().children(cards).into_any())
        }
    }

    pub(crate) fn render_session_tabs(&self, view: &Entity<Self>) -> AnyElement {
        let mut bar = div().flex().flex_row().gap_1().px_4().pt_2();
        // 「工具与授权」而不是「日志」：它只是把消息流里 tool / permission / error
        // 三类重打一遍，没有时间戳与级别，叫「日志」会让人以为是内核日志。
        // 键 `logs` 不动——`session_tab` 会落盘，改键会丢用户已存的状态。
        for (key, label) in [
            ("messages", "消息"),
            ("changes", "改动"),
            ("logs", "工具与授权"),
        ] {
            let active = self.session_tab == key;
            let v = view.clone();
            let key_s = key.to_string();
            bar = bar.child(
                div()
                    .id(format!("session-tab-{key}"))
                    .debug_selector(|| format!("session-tab-{key}"))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(if active { ACCENT } else { MUTED }))
                    .bg(rgb(if active { USER_BUBBLE } else { BG }))
                    .border_1()
                    .border_color(rgb(if active { ACCENT } else { BORDER }))
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &v, |this, cx| {
                            this.set_session_tab(&key_s, cx);
                        });
                    })
                    .child(SharedString::from(label.to_string())),
            );
        }
        bar.into_any()
    }
}
