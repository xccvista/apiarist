//! 状态库测试：audit（第 1/1 片）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    #[test]
    fn audit_events_reject_update_and_delete() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let conn = Connection::open(dir.join("apiarist.db")).unwrap();
        conn.execute(
            "INSERT INTO audit_events(id, at, action) VALUES ('a1', 1, 'test')",
            [],
        )
        .unwrap();
        assert!(conn
            .execute("UPDATE audit_events SET action = 'x' WHERE id = 'a1'", [])
            .is_err());
        assert!(conn
            .execute("DELETE FROM audit_events WHERE id = 'a1'", [])
            .is_err());
        drop(store);
    }

    #[test]
    fn audit_query_filters_prefix_and_keeps_export_fields() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let mut ev = crate::audit::AuditEvent::new(Some("s1".into()), "asset.delete");
        ev.path = Some("/tmp/a".into());
        ev.approval = Some(crate::permission::Approval::Auto);
        ev.hash_before = Some("aa".into());
        ev.hash_after = Some("bb".into());
        ev.detail = Some(serde_json::json!({"purge_at": 123}));
        store.append_audit_event(&ev).unwrap();

        let mut ev2 = crate::audit::AuditEvent::new(Some("s2".into()), "asset.preserve");
        ev2.path = Some("/tmp/b".into());
        store.append_audit_event(&ev2).unwrap();
        let ev3 = crate::audit::AuditEvent::new(Some("s1".into()), "industry.pack.publish");
        store.append_audit_event(&ev3).unwrap();

        let by_session = AuditFilter {
            session_id: Some("s1"),
            limit: 50,
            ..Default::default()
        };
        assert_eq!(store.list_audit_events(&by_session).unwrap().len(), 2);
        assert_eq!(store.count_audit_events(&by_session).unwrap(), 2);

        let by_action = AuditFilter {
            action: Some("asset"),
            limit: 50,
            ..Default::default()
        };
        let rows = store.list_audit_events(&by_action).unwrap();
        assert_eq!(rows.len(), 2, "前缀匹配 asset.*");
        assert!(rows.iter().all(|r| r.action.starts_with("asset.")));

        let by_path = AuditFilter {
            query: Some("/tmp/a"),
            limit: 50,
            ..Default::default()
        };
        let rows = store.list_audit_events(&by_path).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].approval.as_deref(), Some("auto"));
        assert_eq!(rows[0].hash_before.as_deref(), Some("aa"));
        assert_eq!(rows[0].detail["purge_at"], 123);

        let page = AuditFilter {
            limit: 1,
            offset: 1,
            ..Default::default()
        };
        assert_eq!(store.list_audit_events(&page).unwrap().len(), 1);
    }
}
