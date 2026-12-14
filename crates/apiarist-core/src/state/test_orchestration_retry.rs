//! 任务重试与 scope 复活的分片验收（r6b 死锁修复）：终态 scope 里重试必须复活
//! scope 并落事件；stopped/deleted 拒绝；running 不复活。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;

    /// 固定时间基线（测试规范 §4.3：夹具不得依赖当前时间）。
    /// start_task 的租约/预算入参是相对量，断言不校验时间绝对值，固定基线不影响语义。
    const NOW_MS: i64 = 1_700_000_000_000;

    /// 终态 scope（failed/done）里重试：任务进新 epoch，scope 复活为 running，
    /// 落 scope.revived 事件——否则调度器不再推进该 scope，任务永远 pending（r6b 死锁）。
    #[test]
    fn retry_revives_terminal_scope() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        let scope = store
            .create_scope(ScopeInput {
                isolation: "none",
                project_id: "default",
                name: "重试复活",
                mode: "fanout",
                join_semantics: "all",
                max_tasks: 3,
                concurrency: 1,
                budget: &serde_json::json!({}),
                source: "manual",
                notify_session: None,
            })
            .unwrap();
        let task = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "失败任务",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .unwrap();
        store.start_task(&task.id, NOW_MS + 30_000, 10_000).unwrap();
        store.finish_task(&task.id, "failed", None).unwrap();
        store.converge_scope(&scope.id, "failed", None).unwrap();

        assert!(store.retry_task(&task.id).unwrap());
        let t = store.get_task(&task.id).unwrap().unwrap();
        assert_eq!(t.status, "pending", "重试后任务应回到 pending");
        assert_eq!(t.epoch, task.epoch + 1, "epoch 应推进");
        let sc = store
            .list_scopes("default", false)
            .unwrap()
            .into_iter()
            .find(|s| s.id == scope.id)
            .unwrap();
        assert_eq!(sc.status, "running", "终态 scope 应被复活");
        let events = store.list_task_events("default", 50).unwrap();
        assert!(
            events.iter().any(|e| e.kind == "scope.revived"),
            "复活应落 scope.revived 事件"
        );
    }

    /// stopped/deleted 是用户的显式终止：重试直接拒绝，任务状态不动，
    /// 不再给出「已重试」的假承诺。
    #[test]
    fn retry_on_stopped_scope_is_rejected() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        let scope = store
            .create_scope(ScopeInput {
                isolation: "none",
                project_id: "default",
                name: "已停止",
                mode: "fanout",
                join_semantics: "all",
                max_tasks: 3,
                concurrency: 1,
                budget: &serde_json::json!({}),
                source: "manual",
                notify_session: None,
            })
            .unwrap();
        let task = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "失败任务",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .unwrap();
        store.start_task(&task.id, NOW_MS + 30_000, 10_000).unwrap();
        store.finish_task(&task.id, "failed", None).unwrap();
        store.set_scope_status(&scope.id, "stopped").unwrap();

        let err = store.retry_task(&task.id).unwrap_err();
        assert!(
            err.to_string().contains("已停止"),
            "拒绝文案要说明原因：{err}"
        );
        let t = store.get_task(&task.id).unwrap().unwrap();
        assert_eq!(t.status, "failed", "拒绝后任务状态不得变动");
        assert_eq!(t.epoch, task.epoch, "拒绝后 epoch 不得推进");
    }

    /// running scope 里重试：照常进新 epoch，但不复活、不落 scope.revived。
    #[test]
    fn retry_on_running_scope_does_not_revive() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        let scope = store
            .create_scope(ScopeInput {
                isolation: "none",
                project_id: "default",
                name: "进行中",
                mode: "fanout",
                join_semantics: "all",
                max_tasks: 3,
                concurrency: 1,
                budget: &serde_json::json!({}),
                source: "manual",
                notify_session: None,
            })
            .unwrap();
        let task = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "失败任务",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .unwrap();
        store.start_task(&task.id, NOW_MS + 30_000, 10_000).unwrap();
        store.finish_task(&task.id, "failed", None).unwrap();

        assert!(store.retry_task(&task.id).unwrap());
        assert_eq!(store.get_task(&task.id).unwrap().unwrap().status, "pending");
        let sc = store
            .list_scopes("default", false)
            .unwrap()
            .into_iter()
            .find(|s| s.id == scope.id)
            .unwrap();
        assert_eq!(sc.status, "running");
        let events = store.list_task_events("default", 50).unwrap();
        assert!(
            !events.iter().any(|e| e.kind == "scope.revived"),
            "running scope 重试不应落复活事件"
        );
    }
}
