//! 消息卡外壳：组装标题、页脚时钟与各类卡片主体。

use super::message_card_widgets::plain_text;
use super::message_cards::{clock_text, CardKind};
use crate::ui::*;

impl ApiaristView {
    pub(crate) fn toggle_tool_card(&mut self, key: String) {
        if let Some(m) = self.messages.iter_mut().find(|m| m.key == key) {
            m.tool_open = !m.tool_open;
        }
    }

    /// 消息卡主体（含标签与页脚时钟），由会话消息循环调用。
    pub(crate) fn render_message_card(
        &mut self,
        view: &Entity<Self>,
        m: &MessageItem,
        order: u64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind = CardKind::from_message(m);
        let body = match kind {
            // 系统卡固定纯文本：内核注入的提示不参与 markdown 猜测。
            CardKind::System => vec![plain_text(&m.content)],
            _ => self.render_simple_card(kind, view, m, order, cx),
        };
        let mut card = div()
            .flex()
            .flex_col()
            .gap_1()
            .max_w(px(760.))
            .px_3()
            .py_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .child(
                div()
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(kind.color()))
                    .child(SharedString::from(kind.title().to_string())),
            );
        for item in body {
            card = card.child(item);
        }
        let clock = clock_text(&m.created_at);
        if !clock.is_empty() {
            card = card.child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(clock)),
            );
        }
        card.into_any()
    }
}
