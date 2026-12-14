//! 状态库测试：permissions（第 1/2 片，请求队列部分见 test_permission_requests）。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;
    use serde_json::json;

    #[test]
    fn scope_control_mode_defaults_and_updates() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let project = store.ensure_default_project().unwrap();
        let scope = store
            .create_scope(ScopeInput {
                isolation: "none",
                project_id: &project.id,
                name: "接管测试",
                mode: "fanout",
                join_semantics: "all",
                max_tasks: 3,
                concurrency: 2,
                budget: &json!({}),
                source: "manual",
                notify_session: None,
            })
            .unwrap();
        assert_eq!(scope.control_mode, "auto");
        store.set_scope_control_mode(&scope.id, "human").unwrap();
        assert_eq!(
            store.get_scope(&scope.id).unwrap().unwrap().control_mode,
            "human"
        );
        assert!(store.set_scope_control_mode(&scope.id, "bad").is_err());
        drop(store);
    }

    #[cfg(unix)]
    #[test]
    fn unix_permissions_for_data_dir_and_db() {
        use std::os::unix::fs::PermissionsExt;
        let root = temp_dir();
        let data = root.join("data");
        let db = data.join("apiarist.db");
        let store = Store::open(&db).unwrap();

        let dir_mode = std::fs::metadata(&data).unwrap().permissions().mode() & 0o777;
        assert_eq!(dir_mode, 0o700, "数据目录应为 0700");
        let db_mode = std::fs::metadata(&db).unwrap().permissions().mode() & 0o777;
        assert_eq!(db_mode, 0o600, "状态库应为 0600");
        for suffix in ["-wal", "-shm"] {
            let p = format!("{}{}", db.display(), suffix);
            if let Ok(meta) = std::fs::metadata(&p) {
                assert_eq!(meta.permissions().mode() & 0o777, 0o600, "{p} 应为 0600");
            }
        }
        drop(store);
    }

    #[test]
    fn permission_grants_and_event_cursor_roundtrip() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();

        store
            .upsert_permission_grant(GrantInput {
                id: "g1",
                session_id: "s1",
                kind: "exec",
                scope: None,
                server: None,
                tool: None,
                source: Some("req1"),
                origin: "session",
            })
            .unwrap();
        let rows = store.list_permission_grants(Some("s1"), false).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0]["origin"], "session");
        assert_eq!(rows[0]["source"], "req1");

        // 重复授权同一键只刷新，不新增。
        store
            .upsert_permission_grant(GrantInput {
                id: "g2",
                session_id: "s1",
                kind: "exec",
                scope: None,
                server: None,
                tool: None,
                source: Some("req2"),
                origin: "session",
            })
            .unwrap();
        assert_eq!(
            store
                .list_permission_grants(Some("s1"), false)
                .unwrap()
                .len(),
            1
        );

        let replayable = store
            .append_client_event(
                Some("s1"),
                None,
                "asset.state",
                true,
                &serde_json::json!({"id": 1}),
            )
            .unwrap();
        let approval = store
            .append_client_event(
                Some("s1"),
                None,
                "permission.requested",
                false,
                &serde_json::json!({}),
            )
            .unwrap();
        assert!(approval > replayable);

        let events = store.client_events_after(0, 20).unwrap();
        assert_eq!(events.len(), 1, "批准类事件不得参与重放");
        assert_eq!(events[0]["kind"], "asset.state");
        assert_eq!(store.client_max_seq().unwrap(), approval);
        assert_eq!(store.client_cursor_get("view").unwrap(), 0);
        store.client_cursor_set("view", approval).unwrap();
        assert_eq!(store.client_cursor_get("view").unwrap(), approval);

        let gid = store.list_permission_grants(Some("s1"), false).unwrap()[0]["id"]
            .as_str()
            .unwrap()
            .to_string();
        assert_eq!(
            store
                .revoke_permission_grants(Some(&gid), None, None, None, None, 123)
                .unwrap(),
            1
        );
        assert!(store
            .list_permission_grants(Some("s1"), false)
            .unwrap()
            .is_empty());
        assert_eq!(
            store
                .list_permission_grants(Some("s1"), true)
                .unwrap()
                .len(),
            1
        );
        assert_eq!(store.delete_permission_grants_for_session("s1").unwrap(), 1);
    }

    #[test]
    fn v15_permission_request_lifecycle_and_expire() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store
            .insert_permission_request(PermissionRequestInput {
                id: "r1",
                session_id: "s1",
                kind: "fs",
                summary: "读文件",
                detail: "/tmp/a",
                scope: "/tmp",
                grant_json: Some("{\"PathPrefix\":\"/tmp\"}"),
            })
            .unwrap();
        store
            .insert_permission_request(PermissionRequestInput {
                id: "r2",
                session_id: "s1",
                kind: "exec",
                summary: "执行",
                detail: "cmd",
                scope: "exec",
                grant_json: None,
            })
            .unwrap();
        assert_eq!(
            store
                .list_permission_requests(Some("pending"))
                .unwrap()
                .len(),
            2
        );
        // resolve 只作用于 pending，不覆盖已结束项
        assert_eq!(
            store
                .resolve_permission_request("r1", "resolved", Some("allow_once"))
                .unwrap(),
            1
        );
        assert_eq!(
            store
                .resolve_permission_request("r1", "timeout", None)
                .unwrap(),
            0
        );
        // 重启恢复：遗留 pending 全部 timeout，已结束项不被改写
        let expired = store.expire_pending_requests().unwrap();
        assert_eq!(expired, vec!["r2"]);
        let all = store.list_permission_requests(None).unwrap();
        let r1 = all.iter().find(|r| r["requestId"] == "r1").unwrap();
        let r2 = all.iter().find(|r| r["requestId"] == "r2").unwrap();
        assert_eq!(r1["state"], "resolved");
        assert_eq!(r1["decision"], "allow_once");
        assert_eq!(r2["state"], "timeout");
        assert!(store
            .list_permission_requests(Some("pending"))
            .unwrap()
            .is_empty());
    }
}
