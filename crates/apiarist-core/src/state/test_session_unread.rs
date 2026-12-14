//! 状态库测试：会话未读游标（#130，v22 `sessions.last_read_at`）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    /// 游标为 NULL 即「从未打开过」，此时**全部**助手侧消息都算未读。
    /// 这正是 v22 迁移要把游标回填成 `updated_at` 的原因：不回填，老库一升级
    /// 就会把每一条历史消息都算成未读，会话列瞬间全是红点。
    #[test]
    fn null_cursor_counts_every_assistant_message() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let sid = store
            .create_session("cursor null", None, None, None, None, "main")
            .unwrap()
            .id;
        store.add_message(&sid, "user", "问", None).unwrap();
        store.add_message(&sid, "assistant", "答一", None).unwrap();
        store.add_message(&sid, "assistant", "答二", None).unwrap();
        store.mark_session_read(&sid).unwrap();

        // 手工把游标打回 NULL，模拟「从没打开过」的会话。
        {
            let conn = store.conn();
            conn.execute(
                "UPDATE sessions SET last_read_at = NULL WHERE id = ?1",
                rusqlite::params![sid],
            )
            .unwrap();
        }

        let row = store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|s| s.id == sid)
            .unwrap();
        assert_eq!(row.unread_count, 2, "游标为 NULL 时两条助手回复都该算未读");
    }

    #[test]
    fn unread_counts_assistant_messages_only_and_clears_after_mark_read() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let sid = store
            .create_session("unread only", None, None, None, None, "main")
            .unwrap()
            .id;
        store.add_message(&sid, "user", "问", None).unwrap();
        store.add_message(&sid, "assistant", "答一", None).unwrap();
        store.add_message(&sid, "assistant", "答二", None).unwrap();

        let row = store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|s| s.id == sid)
            .unwrap();
        assert_eq!(row.unread_count, 2, "用户自己写的消息不应计入未读");

        store.mark_session_read(&sid).unwrap();

        let row = store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|s| s.id == sid)
            .unwrap();
        assert_eq!(row.unread_count, 0, "mark_session_read 后未读应清零");
    }

    #[test]
    fn mark_session_read_moves_cursor_but_not_updated_at() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let sid = store
            .create_session("cursor move", None, None, None, None, "main")
            .unwrap()
            .id;
        store.add_message(&sid, "assistant", "答", None).unwrap();

        let before = store
            .list_sessions()
            .unwrap()
            .into_iter()
            .find(|s| s.id == sid)
            .unwrap();
        assert!(before.unread_count > 0, "落一条助手消息后未读应大于 0");

        let (_, before_updated_at) = {
            let conn = store.conn();
            conn.query_row(
                "SELECT last_read_at, updated_at FROM sessions WHERE id = ?1",
                rusqlite::params![sid],
                |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?)),
            )
            .unwrap()
        };

        store.mark_session_read(&sid).unwrap();

        let (last_read_at, updated_at) = {
            let conn = store.conn();
            conn.query_row(
                "SELECT last_read_at, updated_at FROM sessions WHERE id = ?1",
                rusqlite::params![sid],
                |r| Ok((r.get::<_, Option<String>>(0)?, r.get::<_, String>(1)?)),
            )
            .unwrap()
        };
        assert!(
            last_read_at.is_some(),
            "mark_session_read 应写入 last_read_at 游标"
        );
        assert_eq!(
            updated_at, before_updated_at,
            "mark_session_read 不应修改 updated_at"
        );
    }

    #[test]
    fn mark_session_read_rejects_unknown_session() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        assert!(
            store.mark_session_read("no-such-session").is_err(),
            "未知会话 id 必须报错"
        );
    }
}
