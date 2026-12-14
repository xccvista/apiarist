//! 状态库测试：sessions（第 1/1 片）。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;

    /// 建 scope 的公共入参（只有项目 / 名称可变）：D9 字段面扩充后在此收口，
    /// 避免每个测试点逐字段展开。
    static EMPTY_BUDGET: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();
    fn scope_input<'a>(project_id: &'a str, name: &'a str) -> ScopeInput<'a> {
        ScopeInput {
            isolation: "none",
            project_id,
            name,
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 2,
            concurrency: 2,
            budget: EMPTY_BUDGET.get_or_init(|| serde_json::json!({})),
            source: "manual",
            notify_session: None,
        }
    }

    #[test]
    fn session_auth_mode_defaults_updates_and_rejects_invalid() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let session = store
            .create_session("auth mode test", None, None, None, None, "main")
            .unwrap()
            .id;

        assert_eq!(store.session_auth_mode(&session).unwrap(), "memory");

        store.set_session_auth_mode(&session, "auto").unwrap();
        assert_eq!(store.session_auth_mode(&session).unwrap(), "auto");

        assert!(store.set_session_auth_mode(&session, "bogus").is_err());
    }

    /// 审计事件的项目归属由 `session_id` 推导（v19）：能按项目过滤，
    /// 且无会话的事件（内核级动作）不会被算进任何项目。
    #[test]
    fn audit_events_are_attributed_to_session_project() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let p1 = store.ensure_default_project().unwrap();
        let p2 = store.create_project("第二项目", None).unwrap();
        let s1 = store
            .create_session("s1", None, None, None, Some(&p1.id), "main")
            .unwrap();
        let s2 = store
            .create_session("s2", None, None, None, Some(&p2.id), "main")
            .unwrap();

        for sid in [Some(s1.id.clone()), Some(s2.id.clone()), None] {
            store
                .append_audit_event(&crate::audit::AuditEvent::new(sid, "asset.write"))
                .unwrap();
        }

        let filter = AuditFilter {
            session_id: None,
            action: None,
            query: None,
            limit: 50,
            offset: 0,
        };
        assert_eq!(
            store.count_audit_events(&filter).unwrap(),
            3,
            "不过滤时三条都在"
        );
        assert_eq!(
            store
                .count_audit_events_scoped(&filter, Some(&p1.id))
                .unwrap(),
            1
        );
        let rows = store
            .list_audit_events_scoped(&filter, Some(&p2.id))
            .unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].session_id.as_deref(), Some(s2.id.as_str()));

        drop(store);
    }

    #[test]
    fn projects_and_session_attribution() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let default = store.ensure_default_project().unwrap();
        assert_eq!(default.id, "default");

        // 遗留会话（project_id NULL）在 ensure 时挂到默认项目。
        let legacy = store
            .create_session("旧会话", None, None, None, None, "main")
            .unwrap();
        assert_eq!(legacy.project_id, None);
        store.ensure_default_project().unwrap();
        assert_eq!(
            store
                .get_session(&legacy.id)
                .unwrap()
                .unwrap()
                .project_id
                .as_deref(),
            Some("default")
        );

        let p = store.create_project("文档项目", Some("/tmp/docs")).unwrap();
        store.set_session_project(&legacy.id, &p.id).unwrap();
        let listed = store.list_projects().unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(listed[0].id, "default", "默认项目排最前");
        let moved = listed.iter().find(|x| x.id == p.id).unwrap();
        assert_eq!(moved.session_count, 1);

        store.rename_project(&p.id, "文档项目 2").unwrap();
        assert_eq!(
            store.get_project(&p.id).unwrap().unwrap().name,
            "文档项目 2"
        );
        store.delete_project(&p.id).unwrap();
        assert!(store.get_project(&p.id).unwrap().is_none());
        assert!(store.delete_project("default").is_err(), "默认项目不可删除");
    }

    #[test]
    fn chaos_only_touches_current_project_and_worker_session_is_recorded() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        let other = store.create_project("另一个项目", None).unwrap();

        let a = store.create_scope(scope_input("default", "A")).unwrap();
        let ta = store
            .create_task(TaskInput {
                scope_id: &a.id,
                title: "A 任务",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .unwrap();
        let b = store.create_scope(scope_input(&other.id, "B")).unwrap();
        let tb = store
            .create_task(TaskInput {
                scope_id: &b.id,
                title: "B 任务",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .unwrap();
        let now = now_ms();
        store.start_task(&ta.id, now + 60_000, 60_000).unwrap();
        store.start_task(&tb.id, now + 60_000, 60_000).unwrap();

        // 只让当前项目租约到期，另一个项目不受影响。
        assert_eq!(store.expire_project_leases("default").unwrap(), 1);
        assert_eq!(
            store.get_task(&ta.id).unwrap().unwrap().lease_until,
            Some(0)
        );
        assert_eq!(
            store.get_task(&tb.id).unwrap().unwrap().lease_until,
            Some(now + 60_000)
        );

        let session = store
            .create_session(
                "worker: A 任务",
                None,
                None,
                None,
                Some("default"),
                "worker",
            )
            .unwrap();
        assert!(store.attach_task_session(&ta.id, &session.id).unwrap());
        assert_eq!(
            store
                .get_task(&ta.id)
                .unwrap()
                .unwrap()
                .parent_session_id
                .as_deref(),
            Some(session.id.as_str())
        );

        assert_eq!(store.fail_open_tasks("default").unwrap(), 1);
        assert_eq!(store.get_task(&ta.id).unwrap().unwrap().status, "failed");
        assert_eq!(store.get_task(&tb.id).unwrap().unwrap().status, "running");
    }

    #[test]
    fn archive_project_checks_live_session_and_open_tasks() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        let p = store.create_project("待归档", None).unwrap();

        // 未结束会话阻止归档。
        let s = store
            .create_session("live", None, None, None, Some(&p.id), "main")
            .unwrap();
        assert!(store.archive_project(&p.id).is_err());
        store.close_session(&s.id).unwrap();

        // 未终态任务阻止归档。
        let scope = store.create_scope(scope_input(&p.id, "归档")).unwrap();
        let t = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "未完成",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .unwrap();
        assert!(store.archive_project(&p.id).is_err());
        store
            .finish_task(&t.id, "verified", Some("verified"))
            .unwrap();

        store.archive_project(&p.id).unwrap();
        assert_eq!(
            store.get_project(&p.id).unwrap().unwrap().status,
            "archived"
        );
        // 归档后停止新建会话与定时。
        let sched = ScheduleInput {
            project_id: &p.id,
            pack_id: "pack",
            flow: "flow",
            name: "定时",
            cron: "*/5 * * * *",
            output: None,
            next_run_at: None,
            notify_session: None,
        };
        let err = store
            .create_session("new", None, None, None, Some(&p.id), "main")
            .unwrap_err()
            .to_string();
        assert!(err.contains("项目已归档"), "会话：{err}");
        let err = store.create_schedule(sched).unwrap_err().to_string();
        assert!(err.contains("项目已归档"), "定时：{err}");
        let err = store.archive_project("default").unwrap_err().to_string();
        assert!(err.contains("不可归档"), "默认项目：{err}");
    }

    #[test]
    fn session_delete_cascades_permission_grants() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let s = store
            .create_session("s", None, None, None, None, "main")
            .unwrap();
        store
            .upsert_permission_grant(GrantInput {
                id: "g",
                session_id: &s.id,
                kind: "exec",
                scope: None,
                server: None,
                tool: None,
                source: None,
                origin: "session",
            })
            .unwrap();
        assert!(store.delete_session(&s.id).unwrap());
        assert!(store
            .list_permission_grants(Some(&s.id), true)
            .unwrap()
            .is_empty());
    }
}
