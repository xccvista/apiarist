//! 状态库测试：projects（第 1/1 片）。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;
    use rusqlite::params;

    /// 删项目要级联清干净挂在其下的行（B12），但审计账本一条都不许少。
    #[test]
    fn delete_project_cascades_children_but_keeps_audit() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let p1 = store.ensure_default_project().unwrap();
        let p2 = store.create_project("待删项目", None).unwrap();

        let s2 = store
            .create_session("s2", None, None, None, Some(&p2.id), "main")
            .unwrap();
        store.add_message(&s2.id, "user", "hello", None).unwrap();
        store
            .create_inbox_item(InboxItemInput {
                project_id: &p2.id,
                session_id: Some(&s2.id),
                kind: "notice",
                title: "一条待办",
                reason: None,
                risk: "low",
                payload: None,
                source: None,
            })
            .unwrap();
        store.create_spec(&p2.id, "需求 A").unwrap();
        store
            .insert_trash_item(TrashItemInput {
                session_id: &s2.id,
                project_id: Some(&p2.id),
                original_path: "/tmp/a.txt",
                stored_path: "/tmp/trash/a.txt",
                kind: "file",
                size: 3,
                hash: None,
                expires_at: 0,
                approval: "inbox",
                asset_id: None,
            })
            .unwrap();
        store
            .append_audit_event(&crate::audit::AuditEvent::new(
                Some(s2.id.clone()),
                "asset.write",
            ))
            .unwrap();

        // 资产与引用直接落库：`assets::register` 要求路径真实存在。
        {
            let conn = Connection::open(dir.join("apiarist.db")).unwrap();
            conn.execute(
                "INSERT INTO assets(id, project_id, session_id, name, path, kind, state, size,
                                    ref_count, origin, restorable, created_at, updated_at)
                 VALUES ('as2', ?1, ?2, 'a.txt', '/tmp/a.txt', 'doc', 'artifact', 3, 1, 'session', 1, 1, 1)",
                params![&p2.id, &s2.id],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO asset_refs(id, asset_id, kind, ref_id, at)
                 VALUES ('r2', 'as2', 'session', 'x', 1)",
                [],
            )
            .unwrap();
        }

        store.delete_project(&p2.id).unwrap();

        let conn = Connection::open(dir.join("apiarist.db")).unwrap();
        for table in ["sessions", "assets", "specs", "inbox_items", "trash_items"] {
            let n: i64 = conn
                .query_row(
                    &format!("SELECT COUNT(*) FROM {table} WHERE project_id = ?1"),
                    params![&p2.id],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 0, "{table} 应被级联清空");
        }
        for table in ["messages", "asset_refs"] {
            let n: i64 = conn
                .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 0, "{table} 应随父行清空");
        }
        let audits: i64 = conn
            .query_row("SELECT COUNT(*) FROM audit_events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(audits, 1, "审计账本不允许被级联删除");
        assert!(store.get_project(&p2.id).unwrap().is_none());
        assert!(
            store.get_project(&p1.id).unwrap().is_some(),
            "其它项目不受影响"
        );
    }

    /// 改绑项目目录：必须已存在、不能抢别人的目录、只改指向。
    #[test]
    fn rebind_project_dir_validates_and_updates() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let a = dir.join("a");
        let b = dir.join("b");
        let c = dir.join("c");
        for p in [&a, &b, &c] {
            std::fs::create_dir_all(p).unwrap();
        }
        let p1 = store
            .create_project("p1", Some(a.to_str().unwrap()))
            .unwrap();
        store
            .create_project("p2", Some(b.to_str().unwrap()))
            .unwrap();

        assert!(
            store
                .set_project_root_dir(&p1.id, b.to_str().unwrap())
                .is_err(),
            "不能改绑到其它项目已占用的目录"
        );
        assert!(
            store
                .set_project_root_dir(&p1.id, "/definitely/not/a/real/dir")
                .is_err(),
            "不存在的目录要拒绝"
        );

        let updated = store
            .set_project_root_dir(&p1.id, c.to_str().unwrap())
            .unwrap();
        assert_eq!(
            updated.root_dir.as_deref(),
            std::fs::canonicalize(&c).unwrap().to_str()
        );
    }
}
