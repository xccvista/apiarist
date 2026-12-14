//! 状态库测试：orchestration（第 1/2 片：生命周期主链、终态吸收、重置守卫；
//! 子任务创建校验见 test_orchestration_tasks.rs，事件面（含不可变/去重）见
//! test_orchestration_events.rs，outbox 投递见 test_outbox.rs）。
//!
//! 原为单条 155 行巨型用例（测试评审报告 T4 违规），现按「一用例一行为」拆分。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;

    /// 临时库 + 默认项目的标准起手。
    fn fresh_store() -> (TempDir, Store) {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        (dir, store)
    }

    fn setup_scope(store: &Store, name: &str) -> ScopeRow {
        let budget = serde_json::json!({"leaseMs": 30000, "budgetMs": 18000});
        let scope = store
            .create_scope(ScopeInput {
                isolation: "none",
                project_id: "default",
                name,
                mode: "fanout",
                join_semantics: "all",
                max_tasks: 3,
                concurrency: 2,
                budget: &budget,
                source: "manual",
                notify_session: None,
            })
            .unwrap();
        store
            .append_task_event(TaskEventInput {
                project_id: "default",
                scope_id: Some(&scope.id),
                task_id: None,
                kind: "scope.created",
                category: "control",
                message: "创建编排",
                payload: None,
                dedupe_key: None,
            })
            .unwrap();
        scope
    }

    /// 建一个 llm 任务并跑完整链到 verified（start → 心跳 → 等授权 → 恢复 → 声明 → 定稿）。
    fn verified_task(store: &Store, scope: &ScopeRow, title: &str) -> TaskRow {
        let task = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title,
                description: None,
                model: Some("m"),
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .unwrap();
        assert!(store
            .start_task(&task.id, now_ms() + 30_000, 18_000)
            .unwrap());
        assert!(store.task_heartbeat(&task.id, now_ms() + 30_000).unwrap());
        assert!(store.set_task_awaiting(&task.id).unwrap());
        assert!(store.resume_task(&task.id, 18_000).unwrap());
        let claim = serde_json::json!({"text": "已完成"});
        let evidence = serde_json::json!([{"kind": "file", "path": "a.md"}]);
        assert!(store.submit_claim(&task.id, &claim, &evidence).unwrap());
        assert!(store
            .finish_task(&task.id, "verified", Some("verified"))
            .unwrap());
        store.get_task(&task.id).unwrap().unwrap()
    }

    /// 主链：pending → running → awaiting（预算挂起）→ verifying → verified。
    #[test]
    fn task_lifecycle_runs_pending_to_verified() {
        let (_dir, store) = fresh_store();
        let scope = setup_scope(&store, "并行检索");
        let task = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "子任务 A",
                description: None,
                model: Some("m"),
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .unwrap();
        assert_eq!(task.status, "pending");
        assert_eq!(task.kind, "llm");
        assert_eq!(task.command, None);
        assert!(store
            .start_task(&task.id, now_ms() + 30_000, 18_000)
            .unwrap());
        assert_eq!(store.get_task(&task.id).unwrap().unwrap().status, "running");

        // 心跳清阶梯；等授权时预算挂起为 NULL。
        assert!(store.task_heartbeat(&task.id, now_ms() + 30_000).unwrap());
        assert!(store.set_task_awaiting(&task.id).unwrap());
        let awaiting = store.get_task(&task.id).unwrap().unwrap();
        assert_eq!(awaiting.status, "awaiting");
        assert_eq!(awaiting.budget_remaining_ms, None);
        assert!(store.resume_task(&task.id, 18_000).unwrap());

        // 完成声明 + 证据 → verifying → verified。
        let claim = serde_json::json!({"text": "已完成"});
        let evidence = serde_json::json!([{"kind": "file", "path": "a.md"}]);
        assert!(store.submit_claim(&task.id, &claim, &evidence).unwrap());
        assert_eq!(
            store.get_task(&task.id).unwrap().unwrap().status,
            "verifying"
        );
        assert!(store
            .finish_task(&task.id, "verified", Some("verified"))
            .unwrap());
        assert_eq!(
            store.get_task(&task.id).unwrap().unwrap().status,
            "verified"
        );
    }

    /// 终态吸收：verified 后再次完成不生效；迟到产物只记录、不改状态。
    #[test]
    fn terminal_state_absorbs_late_finish_and_keeps_artifacts() {
        let (_dir, store) = fresh_store();
        let scope = setup_scope(&store, "终态吸收");
        let task = verified_task(&store, &scope, "子任务 A");

        assert!(
            !store
                .finish_task(&task.id, "failed", Some("failed"))
                .unwrap(),
            "终态吸收：再次完成不应生效"
        );
        // 迟到产物仍保留，状态不变。
        let status = store
            .append_task_artifact(&task.id, &serde_json::json!({"path": "late.txt"}))
            .unwrap();
        assert_eq!(status.as_deref(), Some("verified"));
        assert_eq!(
            store
                .get_task(&task.id)
                .unwrap()
                .unwrap()
                .artifacts
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            1
        );
    }

    /// 守卫：存在未终态任务时重置与项目删除都被拒；全部终态后重置清空 scope 与事件。
    #[test]
    fn reset_and_delete_wait_for_all_tasks_terminal() {
        let (_dir, store) = fresh_store();
        let scope = setup_scope(&store, "重置守卫");
        verified_task(&store, &scope, "子任务 A");
        let pending_task = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "子任务 B",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .unwrap();

        assert!(
            store.reset_project_orchestration("default").is_err(),
            "存在未终态任务时不应允许重置"
        );
        assert!(
            store.delete_project("default").is_err(),
            "存在未终态任务时不应允许删除项目"
        );

        assert!(store
            .start_task(&pending_task.id, now_ms() + 1_000, 1_000)
            .unwrap());
        assert!(store
            .finish_task(&pending_task.id, "cancelled", None)
            .unwrap());
        store.reset_project_orchestration("default").unwrap();
        assert!(
            store.list_scopes("default", true).unwrap().is_empty(),
            "重置后 scope 应清空"
        );
        assert!(
            store.list_task_events("default", 100).unwrap().is_empty(),
            "重置后事件应清空"
        );
    }

    /// v25（台账 D9b）：schedules.notify_session 往返——创建固化、get/list 可读回；
    /// 不传默认 None（收敛时收件箱 + warn 兜底）。
    #[test]
    fn schedule_notify_session_round_trip() {
        let (_dir, store) = fresh_store();
        let pinned = store
            .create_schedule(ScheduleInput {
                project_id: "default",
                pack_id: "pack",
                flow: "flow",
                name: "固定收件人",
                cron: "0 9 * * *",
                output: None,
                next_run_at: None,
                notify_session: Some("s1"),
            })
            .unwrap();
        assert_eq!(pinned.notify_session.as_deref(), Some("s1"));
        let back = store.get_schedule(&pinned.id).unwrap().unwrap();
        assert_eq!(back.notify_session.as_deref(), Some("s1"));
        let bare = store
            .create_schedule(ScheduleInput {
                project_id: "default",
                pack_id: "pack",
                flow: "flow",
                name: "无收件人",
                cron: "0 10 * * *",
                output: None,
                next_run_at: None,
                notify_session: None,
            })
            .unwrap();
        assert_eq!(bare.notify_session, None);
        let listed = store.list_schedules(Some("default")).unwrap();
        assert_eq!(listed.len(), 2);
        assert_eq!(
            listed.iter().filter(|s| s.notify_session.is_some()).count(),
            1
        );
    }

    /// v27：`scope.isolation` 落库往返；取值校验收口在 `create_scope`（RPC / CLI 只透传）。
    #[test]
    fn scope_isolation_roundtrip_and_validation() {
        let (_dir, store) = fresh_store();
        let budget = serde_json::json!({});
        let mk = |name: &str, isolation: &str| {
            store.create_scope(ScopeInput {
                isolation,
                project_id: "default",
                name,
                mode: "fanout",
                join_semantics: "all",
                max_tasks: 3,
                concurrency: 2,
                budget: &budget,
                source: "manual",
                notify_session: None,
            })
        };
        assert_eq!(mk("无隔离", "none").unwrap().isolation, "none");
        let iso = mk("worktree 隔离", "worktree").unwrap();
        assert_eq!(iso.isolation, "worktree");
        let back = store.get_scope(&iso.id).unwrap().unwrap();
        assert_eq!(back.isolation, "worktree", "读回应与写入一致");
        let err = mk("非法取值", "symlink").unwrap_err();
        assert!(
            err.to_string().contains("isolation 取值"),
            "拒绝文案：{err}"
        );
    }
}
