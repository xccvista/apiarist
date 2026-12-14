//! 状态库测试：会话分叉（D3 /fork，消息前缀复制）。

use super::tests_common::{temp_dir, TempDir};
use crate::state::*;
use rusqlite::params;

fn fixture() -> (TempDir, Store) {
    let dir = temp_dir();
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    store.ensure_default_project().unwrap();
    (dir, store)
}

/// 直查 (content, revision) 历史：MessageRow 不带 revision，断言 revision
/// 一致性必须绕过它直读表。
fn history(store: &Store, session: &str) -> Vec<(String, i64)> {
    let conn = store.conn();
    let rows = conn
        .prepare(
            "SELECT content, COALESCE(revision, 0) FROM messages
         WHERE session_id = ?1 ORDER BY id",
        )
        .unwrap()
        .query_map(params![session], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .filter_map(|r| r.ok())
        .collect();
    rows
}

fn new_session(store: &Store, name: &str) -> String {
    store
        .create_session(name, None, None, None, Some("default"), "main")
        .unwrap()
        .id
}

#[test]
fn copy_messages_prefix_duplicates_history_with_revisions() {
    let (_dir, store) = fixture();
    let src = new_session(&store, "源会话");
    store.add_message(&src, "user", "第一问", None).unwrap();
    store
        .add_message(&src, "assistant", "第一答", None)
        .unwrap();
    store.add_message(&src, "user", "第二问", None).unwrap();
    store
        .add_message(&src, "assistant", "第二答", None)
        .unwrap();
    let dst = new_session(&store, "分叉自 源会话");

    let copied = store.copy_messages_prefix(&src, &dst, None).unwrap();

    assert_eq!(copied, 4, "全量复制应带走全部消息");
    assert_eq!(
        history(&store, &dst),
        history(&store, &src),
        "分叉历史须与源会话逐条一致（内容 + revision）"
    );
}

#[test]
fn copy_messages_prefix_truncates_at_revision() {
    let (_dir, store) = fixture();
    let src = new_session(&store, "源会话");
    store.add_message(&src, "user", "第一问", None).unwrap();
    store
        .add_message(&src, "assistant", "第一答", None)
        .unwrap();
    store.add_message(&src, "user", "第二问", None).unwrap();
    let dst = new_session(&store, "分叉");

    let copied = store.copy_messages_prefix(&src, &dst, Some(2)).unwrap();

    assert_eq!(copied, 2, "upto_revision=2 只复制前两条");
    let dst_msgs = store.list_messages(&dst, None).unwrap();
    assert_eq!(
        dst_msgs
            .iter()
            .map(|m| m.content.as_str())
            .collect::<Vec<_>>(),
        vec!["第一问", "第一答"]
    );
    assert_eq!(store.user_message_revisions(&src).unwrap(), vec![1, 3]);
}

#[test]
fn forked_session_writes_do_not_affect_source() {
    let (_dir, store) = fixture();
    let src = new_session(&store, "源会话");
    store.add_message(&src, "user", "第一问", None).unwrap();
    let dst = new_session(&store, "分叉");
    store.copy_messages_prefix(&src, &dst, None).unwrap();

    store
        .add_message(&dst, "user", "分叉里的新问题", None)
        .unwrap();
    store
        .add_message(&src, "user", "源里的新问题", None)
        .unwrap();

    let dst_msgs = store.list_messages(&dst, None).unwrap();
    let src_msgs = store.list_messages(&src, None).unwrap();
    assert_eq!(dst_msgs.len(), 2);
    assert_eq!(src_msgs.len(), 2);
    assert_eq!(dst_msgs[1].content, "分叉里的新问题");
    assert_eq!(src_msgs[1].content, "源里的新问题");
    assert_eq!(
        history(&store, &dst)[1].1,
        2,
        "分叉会话从复制来的最大 revision 继续编号"
    );
}

#[test]
fn dedup_key_is_not_copied_across_sessions() {
    let (_dir, store) = fixture();
    let src = new_session(&store, "源会话");
    store
        .add_message_typed(MessageInput {
            session_id: &src,
            role: "assistant",
            content: "审批卡",
            usage: None,
            reasoning: None,
            tool_json: None,
            kind: "approval",
            dedup_key: Some("req-1"),
        })
        .unwrap();
    let dst = new_session(&store, "分叉");

    // 幂等键是全局部分唯一索引：跨会话携带会撞索引，复制必须置空。
    let copied = store.copy_messages_prefix(&src, &dst, None).unwrap();

    assert_eq!(copied, 1);
    let conn = store.conn();
    let keys: Vec<Option<String>> = conn
        .prepare("SELECT dedup_key FROM messages WHERE session_id = ?1")
        .unwrap()
        .query_map(params![dst], |r| r.get(0))
        .unwrap()
        .filter_map(|r| r.ok())
        .collect();
    assert_eq!(keys, vec![None], "分叉消息的 dedup_key 必须为空");
}
