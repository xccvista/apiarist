//! 状态库测试：changes（第 1/1 片）。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;

    #[test]
    fn change_set_ledger_records_and_rejects_mutation() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let session = store
            .create_session("cs test", None, None, None, None, "main")
            .unwrap()
            .id;

        let create_id = store
            .record_change_set(ChangeSetInput {
                session_id: &session,
                project_id: None,
                task_id: None,
                path: "/tmp/work/a.txt",
                kind: "create",
                hash_before: None,
                hash_after: Some("h-after"),
                before_text: None,
                after_text: Some("a\nb\n"),
            })
            .unwrap();
        assert!(!create_id.is_empty());

        let modify_id = store
            .record_change_set(ChangeSetInput {
                session_id: &session,
                project_id: None,
                task_id: None,
                path: "/tmp/work/a.txt",
                kind: "modify",
                hash_before: Some("h-before"),
                hash_after: Some("h-after2"),
                before_text: Some("a\nb\n"),
                after_text: Some("a\nc\n"),
            })
            .unwrap();

        let rows = store.list_change_sets(&session, None, 100, None).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.dir == "/tmp/work"));

        let got = store.get_change_set(&modify_id).unwrap().unwrap();
        assert_eq!(got.additions, 1);
        assert_eq!(got.deletions, 1);
        assert_eq!(got.after_text.as_deref(), Some("a\nc\n"));

        let summary = store.change_set_summary(&session).unwrap();
        assert_eq!(summary.len(), 1);
        assert_eq!(summary[0]["files"], 2);
        assert_eq!(summary[0]["state"], "pending");

        let conn = store.conn();
        assert!(conn
            .execute("UPDATE change_sets SET bytes = 0", [])
            .is_err());
        drop(conn);
    }
}
