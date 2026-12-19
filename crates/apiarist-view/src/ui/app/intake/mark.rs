//! 单消息只读选区。窗口级复制文本没有消息身份，不能作为标记依据。
use super::*;
use gpui_kit::component::input::Textarea;
use std::ops::Range;

fn persisted(m: &MessageItem) -> Option<i64> {
    if m.role != "user" || m.kind.as_deref() != Some("text") || m.raw_content.trim().is_empty() {
        return None;
    }
    m.key.strip_prefix("db-")?.parse().ok()
}
fn mark_request(sid: &str, id: i64, raw: &str, display: &str, span: Range<usize>) -> Option<Value> {
    if display != raw || raw.get(span.clone())?.trim().is_empty() {
        return None;
    }
    Some(
        json!({"sessionId":sid,"messageId":id,"hash":sha256_hex(raw.as_bytes()),"start":span.start,"end":span.end}),
    )
}
impl ApiaristView {
    fn source_session(&self) -> Option<&str> {
        let sid = self.selected.as_deref()?;
        self.sessions
            .iter()
            .find(|s| s.id == sid && s.project_id.as_deref() == Some(&self.active_project))
            .map(|s| s.id.as_str())
    }
    pub(in crate::ui::app) fn source_mark(
        &self,
        view: Entity<Self>,
        m: &MessageItem,
    ) -> Option<AnyElement> {
        let sid = self.source_session()?.to_owned();
        if !self.connected || self.intake.writing {
            return None;
        }
        // 本地乐观消息没有出处 ID，显式重载后再由用户选定数据库消息。
        if m.role == "user" && m.key.starts_with("local-") && !self.busy {
            return Some(self.source_button(
                &view,
                format!("reload-{}", m.key),
                "刷新已存消息以标记来源",
                move |this, _, cx| {
                    if !this.busy && this.source_session() == Some(&sid) {
                        this.load_messages(sid.clone(), cx);
                    }
                },
            ));
        }
        let id = persisted(m)?;
        let Some((_, field)) = self.intake.fragment.as_ref().filter(|(msg, _)| *msg == id) else {
            return Some(self.source_button(
                &view,
                format!("open-{id}"),
                "标记需求来源",
                move |this, window, cx| {
                    if this.source_session() != Some(&sid) {
                        return;
                    }
                    if let Some(msg) = this.messages.iter().find(|m| persisted(m) == Some(id)) {
                        let field = cx.new(|cx| {
                            TextareaState::new(window, cx)
                                .rows(3)
                                .default_value(msg.raw_content.clone())
                        });
                        this.intake.fragment = Some((id, field));
                    }
                },
            ));
        };
        let mut panel = div()
            .flex()
            .flex_col()
            .gap_1()
            .w(px(340.))
            .text_xs()
            .text_color(rgb(TEXT))
            .child("在下方原文内选取片段，或直接标记整条")
            .child(Textarea::new(field).readonly(true).w_full());
        let mut actions = div().flex().gap_1();
        for (key, label, whole) in [("part", "标记选中片段", false), ("whole", "标记整条", true)]
        {
            let sid = sid.clone();
            actions = actions.child(self.source_button(
                &view,
                format!("{key}-{id}"),
                label,
                move |this, _, cx| {
                    if this.source_session() != Some(&sid) {
                        return;
                    }
                    let Some((_, field)) =
                        this.intake.fragment.as_ref().filter(|(msg, _)| *msg == id)
                    else {
                        return;
                    };
                    let Some(m) = this.messages.iter().find(|m| persisted(m) == Some(id)) else {
                        return;
                    };
                    let field = field.read(cx);
                    let span = if whole {
                        0..m.raw_content.len()
                    } else {
                        field.selected_range()
                    };
                    if let Some(req) = mark_request(&sid, id, &m.raw_content, &field.value(), span)
                    {
                        this.write_source("chain/source/mark", req, cx);
                    } else {
                        this.status = "请重新打开原文并选择非空片段".into();
                    }
                },
            ));
        }
        panel = panel.child(actions.child(self.source_button(
            &view,
            format!("cancel-{id}"),
            "取消",
            |this, _, _| this.intake.fragment = None,
        )));
        Some(panel.into_any())
    }
}

#[cfg(test)]
mod tests {
    use super::mark_request;
    #[test]
    fn changed_or_invalid_span_cannot_be_marked() {
        for (display, span) in [("错", 0..3), ("甲 ", 1..3), ("甲 ", 0..5), ("甲 ", 3..4)] {
            assert!(mark_request("s", 2, "甲 ", display, span).is_none());
        }
    }
}
