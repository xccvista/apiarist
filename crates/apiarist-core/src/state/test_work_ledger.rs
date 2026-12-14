//! 状态库测试：工作态账本（work_ledger，v31）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    fn store() -> (Store, TempDir) {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        (store, dir)
    }

    #[test]
    fn appended_entries_carry_monotonic_seq_within_scope() {
        // D2-T1：append 返回落库行，seq 同 scope 内从 1 起单调递增。
        let (store, _dir) = store();
        let a = store
            .append_ledger_entry("s1", "constraint", "只用 anyhow")
            .unwrap();
        let b = store
            .append_ledger_entry("s1", "correction", "字段名不改")
            .unwrap();
        assert_eq!(a.seq, 1);
        assert_eq!(b.seq, 2);
        assert_eq!(a.status, "active");
        assert!(a.created_at > 0);
        assert_ne!(a.id, b.id);
        // 另一 scope 的 seq 独立起算。
        let other = store
            .append_ledger_entry("s2", "constraint", "别的编排")
            .unwrap();
        assert_eq!(other.seq, 1);
    }

    #[test]
    fn list_active_returns_only_active_rows_ordered_by_seq() {
        // D2-T2：list 只回 active，按 seq 升序；closed 的不出现在结果里。
        let (store, _dir) = store();
        store
            .append_ledger_entry("s1", "constraint", "第一条")
            .unwrap();
        let second = store
            .append_ledger_entry("s1", "open_question", "第二条")
            .unwrap();
        store
            .append_ledger_entry("s1", "context_gap", "第三条")
            .unwrap();
        store.close_ledger_entry(&second.id, "已解决").unwrap();
        let rows = store.list_active_ledger("s1").unwrap();
        let contents: Vec<&str> = rows.iter().map(|r| r.content.as_str()).collect();
        assert_eq!(contents, ["第一条", "第三条"]);
        assert!(rows[0].seq < rows[1].seq);
    }

    #[test]
    fn close_and_supersede_leave_audit_trail_outside_active_set() {
        // D2-T3：close 记 close_reason；supersede 记 superseded_by + reason；都出活跃集。
        let (store, dir) = store();
        let closed = store
            .append_ledger_entry("s1", "correction", "旧结论")
            .unwrap();
        let superseded = store
            .append_ledger_entry("s1", "constraint", "旧约束")
            .unwrap();
        let replacement = store
            .append_ledger_entry("s1", "constraint", "新约束")
            .unwrap();
        store.close_ledger_entry(&closed.id, "已确认作废").unwrap();
        store
            .supersede_ledger_entry(&superseded.id, &replacement.id, "被新约束取代")
            .unwrap();
        let active = store.list_active_ledger("s1").unwrap();
        assert_eq!(active.len(), 1);
        assert_eq!(active[0].content, "新约束");
        // 留痕可回查：直查库看 status 与留痕字段。
        let conn = Connection::open(dir.join("apiarist.db")).unwrap();
        let (status, reason): (String, Option<String>) = conn
            .query_row(
                "SELECT status, close_reason FROM work_ledger WHERE id = ?1",
                rusqlite::params![closed.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "closed");
        assert_eq!(reason.as_deref(), Some("已确认作废"));
        let (status, by): (String, Option<String>) = conn
            .query_row(
                "SELECT status, superseded_by FROM work_ledger WHERE id = ?1",
                rusqlite::params![superseded.id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(status, "superseded");
        assert_eq!(by.as_deref(), Some(replacement.id.as_str()));
    }

    #[test]
    fn append_rejects_unknown_kind_and_empty_content() {
        // D2-T4：kind 词表外与空内容都在写入侧拒绝，不落库。
        let (store, _dir) = store();
        let err = store
            .append_ledger_entry("s1", "rumor", "道听途说")
            .unwrap_err()
            .to_string();
        assert!(err.contains("账本条目类型取值"), "{err}");
        let err = store
            .append_ledger_entry("s1", "constraint", "   ")
            .unwrap_err()
            .to_string();
        assert!(err.contains("不能为空"), "{err}");
        assert!(store.list_active_ledger("s1").unwrap().is_empty());
    }
}
