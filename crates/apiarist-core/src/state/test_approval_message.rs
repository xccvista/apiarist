//! 状态库测试：会话流 approval 卡（v20 `messages.dedup_key`）。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;

    /// 建一个临时库和一个会话，返回 `(store, session_id, 临时目录)`。
    /// 临时目录由 TempDir 守卫在 Drop 时自动清理。
    fn store_with_session() -> (Store, String, TempDir) {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).expect("临时库应能打开");
        let project = store.ensure_default_project().expect("默认项目应能建出");
        let session = store
            .create_session(
                "approval 卡测试",
                None,
                None,
                None,
                Some(&project.id),
                "main",
            )
            .expect("会话应能建出");
        (store, session.id, dir)
    }

    /// 落一张 approval 卡（等价于内核 `PermissionRequest::record_card` 的写入）。
    fn insert_card(store: &Store, session_id: &str, request_id: &str, status: &str) {
        let content = serde_json::json!({
            "requestId": request_id,
            "sessionId": session_id,
            "kind": "fs",
            "status": status,
            "summary": "写目录外文件",
            "detail": "/etc/hosts",
            "scope": "/",
        })
        .to_string();
        store
            .add_message_typed(MessageInput {
                session_id,
                role: "assistant",
                content: &content,
                usage: None,
                reasoning: None,
                tool_json: None,
                kind: "approval",
                dedup_key: Some(&format!("approval:{request_id}")),
            })
            .expect("卡片应能落库");
    }

    /// 读回会话里唯一那条 approval 消息的 `status` 字段。
    fn only_card_status(store: &Store, session_id: &str) -> String {
        let rows = store.list_messages(session_id, None).expect("消息应能读出");
        let cards: Vec<_> = rows.iter().filter(|m| m.kind == "approval").collect();
        assert_eq!(cards.len(), 1, "会话流里应只剩一张卡");
        let value: serde_json::Value =
            serde_json::from_str(&cards[0].content).expect("卡片正文应是 JSON");
        value["status"]
            .as_str()
            .expect("卡片应有 status 字段")
            .to_string()
    }

    #[test]
    fn dedup_key_absent_on_ordinary_messages() {
        let (store, sid, _dir) = store_with_session();
        store
            .add_message_typed(MessageInput {
                session_id: &sid,
                role: "user",
                content: "普通消息",
                usage: None,
                reasoning: None,
                tool_json: None,
                kind: "text",
                dedup_key: None,
            })
            .expect("普通消息应能落库");
        // 普通消息没有幂等键，改写卡片时不该被牵连。
        assert!(
            !store
                .set_approval_card_status("approval:none", "timeout")
                .expect("改写应能安全返回"),
            "不存在的幂等键必须返回 false"
        );
        drop(store);
    }

    #[test]
    fn same_dedup_key_does_not_append_second_row() {
        let (store, sid, _dir) = store_with_session();
        insert_card(&store, &sid, "req-a", "pending");
        insert_card(&store, &sid, "req-a", "pending");
        let rows = store.list_messages(&sid, None).expect("消息应能读出");
        let cards: Vec<_> = rows.iter().filter(|m| m.kind == "approval").collect();
        assert_eq!(cards.len(), 1, "同 requestId 不应追加第二张卡");
        drop(store);
    }

    #[test]
    fn terminal_status_updates_same_row_without_new_message() {
        let (store, sid, _dir) = store_with_session();
        insert_card(&store, &sid, "req-b", "pending");
        let rows = store.list_messages(&sid, None).expect("消息应能读出");
        let n0 = rows.len();
        let card = rows
            .iter()
            .find(|m| m.kind == "approval")
            .expect("应有一张 approval 卡");
        let card_id = card.id;
        let updated = store
            .set_approval_card_status("approval:req-b", "session")
            .expect("改写应能安全返回");
        assert!(updated, "已存在的卡片应能改写为终态");
        let rows = store.list_messages(&sid, None).expect("消息应能读出");
        assert_eq!(rows.len(), n0, "改写终态不应新增消息");
        let card = rows
            .iter()
            .find(|m| m.kind == "approval")
            .expect("应仍有一张 approval 卡");
        assert_eq!(card.id, card_id, "改写终态应落在同一行");
        assert_eq!(
            only_card_status(&store, &sid),
            "session",
            "卡片状态应被改写为 session"
        );
        drop(store);
    }

    #[test]
    fn set_status_on_missing_key_is_false_and_harmless() {
        let (store, sid, _dir) = store_with_session();
        store
            .add_message_typed(MessageInput {
                session_id: &sid,
                role: "user",
                content: "普通消息",
                usage: None,
                reasoning: None,
                tool_json: None,
                kind: "text",
                dedup_key: None,
            })
            .expect("普通消息应能落库");
        let updated = store
            .set_approval_card_status("approval:ghost", "timeout")
            .expect("改写应能安全返回");
        assert!(!updated, "不存在的幂等键必须返回 false");
        let rows = store.list_messages(&sid, None).expect("消息应能读出");
        let text = rows
            .iter()
            .find(|m| m.kind == "text")
            .expect("普通消息应存在");
        assert_eq!(text.content, "普通消息", "普通消息正文不应被改写");
        drop(store);
    }

    #[test]
    fn non_json_card_content_is_left_untouched() {
        let (store, sid, _dir) = store_with_session();
        store
            .add_message_typed(MessageInput {
                session_id: &sid,
                role: "assistant",
                content: "半截卡片",
                usage: None,
                reasoning: None,
                tool_json: None,
                kind: "approval",
                dedup_key: Some("approval:req-c"),
            })
            .expect("非 JSON 卡片应能落库");
        let updated = store
            .set_approval_card_status("approval:req-c", "timeout")
            .expect("改写应能安全返回");
        assert!(!updated, "正文不是 JSON 对象时必须返回 false");
        let rows = store.list_messages(&sid, None).expect("消息应能读出");
        let card = rows
            .iter()
            .find(|m| m.kind == "approval")
            .expect("approval 卡应存在");
        assert_eq!(card.content, "半截卡片", "非 JSON 卡片正文必须保持原文");
        drop(store);
    }
}
