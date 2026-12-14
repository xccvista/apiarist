//! 状态库测试：messages revision（C2 历史提交版本号，v30）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;
    use rusqlite::Connection;

    fn fixture() -> (TempDir, Store) {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        (dir, store)
    }

    fn new_session(store: &Store) -> String {
        store
            .create_session("revision 测试", None, None, None, Some("default"), "main")
            .unwrap()
            .id
    }

    #[test]
    fn messages_carry_monotonic_per_session_revision() {
        let (_dir, store) = fixture();
        let s1 = new_session(&store);
        let s2 = new_session(&store);
        store.add_message(&s1, "user", "一", None).unwrap();
        store.add_message(&s1, "assistant", "二", None).unwrap();
        store.add_message(&s2, "user", "别的会话", None).unwrap();
        let msgs = store.list_messages(&s1, None).unwrap();
        assert_eq!(msgs.len(), 2);
        // revision 单调：经 list_messages_after 验证（按 revision 升序）。
        let after0 = store.list_messages_after(&s1, 0, None).unwrap();
        assert_eq!(after0.len(), 2);
        let after1 = store.list_messages_after(&s1, 1, None).unwrap();
        assert_eq!(after1.len(), 1);
        assert_eq!(after1[0].content, "二");
        // 会话隔离：s2 的 revision 从 1 起，不受 s1 影响。
        let s2msgs = store.list_messages_after(&s2, 0, None).unwrap();
        assert_eq!(s2msgs.len(), 1);
    }

    #[test]
    fn incremental_read_after_watermark_matches_full_read_tail() {
        let (_dir, store) = fixture();
        let s = new_session(&store);
        for i in 0..5 {
            store
                .add_message(&s, "user", &format!("m{i}"), None)
                .unwrap();
        }
        let full = store.list_messages(&s, None).unwrap();
        let incr = store.list_messages_after(&s, 2, None).unwrap();
        assert_eq!(incr.len(), full.len() - 2);
        assert_eq!(
            incr.iter().map(|m| m.content.clone()).collect::<Vec<_>>(),
            full.iter()
                .skip(2)
                .map(|m| m.content.clone())
                .collect::<Vec<_>>(),
            "增量回读须与全量回读的尾部逐字一致"
        );
    }

    #[test]
    fn compaction_summary_carries_revision_one() {
        let (_dir, store) = fixture();
        let s = new_session(&store);
        store.add_message(&s, "user", "旧历史", None).unwrap();
        store.add_message(&s, "assistant", "旧回答", None).unwrap();
        let (removed, _) = store.replace_with_summary(&s, "摘要是这样").unwrap();
        assert_eq!(removed, 2);
        let msgs = store.list_messages(&s, None).unwrap();
        assert_eq!(msgs.len(), 1);
        assert_eq!(msgs[0].kind, "summary");
        // 压缩后新会话段从 revision 1 起（清空即新段，锚点重新计数）。
        let after0 = store.list_messages_after(&s, 0, None).unwrap();
        assert_eq!(after0.len(), 1);
    }

    #[test]
    fn dedup_hit_does_not_consume_a_revision() {
        let (_dir, store) = fixture();
        let s = new_session(&store);
        store
            .add_message_typed(MessageInput {
                session_id: &s,
                role: "assistant",
                content: "审批卡",
                usage: None,
                reasoning: None,
                tool_json: None,
                kind: "approval",
                dedup_key: Some("req-1"),
            })
            .unwrap();
        // 同键重复插入：幂等命中返回 0，不占新 revision。
        let dup = store
            .add_message_typed(MessageInput {
                session_id: &s,
                role: "assistant",
                content: "审批卡",
                usage: None,
                reasoning: None,
                tool_json: None,
                kind: "approval",
                dedup_key: Some("req-1"),
            })
            .unwrap();
        assert_eq!(dup, 0);
        let msgs = store.list_messages_after(&s, 0, None).unwrap();
        assert_eq!(msgs.len(), 1, "幂等命中不得产生新行");
    }

    #[test]
    fn v30_migration_backfills_revision_on_existing_rows() {
        // 模拟旧库：先建无 revision 列的 messages 表并塞数据，再走 Store::open
        // 触发迁移——存量行须按 id 顺序回填 revision。
        let dir = temp_dir();
        let db = dir.join("apiarist.db");
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(
                "CREATE TABLE messages (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    session_id TEXT NOT NULL,
                    role TEXT NOT NULL,
                    content TEXT NOT NULL,
                    usage_json TEXT,
                    created_at TEXT NOT NULL
                );",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO messages(session_id, role, content, created_at)
                 VALUES ('s1', 'user', '旧一', '2026-01-01T00:00:00Z')",
                rusqlite::params![],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO messages(session_id, role, content, created_at)
                 VALUES ('s1', 'user', '旧二', '2026-01-01T00:01:00Z')",
                rusqlite::params![],
            )
            .unwrap();
        }
        let store = Store::open(&db).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        let conn = store.conn();
        let revisions: Vec<i64> = conn
            .prepare("SELECT revision FROM messages ORDER BY id")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .filter_map(|r| r.ok())
            .collect();
        assert_eq!(revisions, vec![1, 2], "存量行须按 id 顺序回填 revision");
    }
}
