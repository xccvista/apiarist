//! 编排事件查询单测（C7a）：`list_task_events_filtered` 的过滤、缺省回退与白名单拒绝。
//!
//! 从 `test_orchestration.rs` 拆出：该文件已逼近 300 行门禁线，事件查询是独立职责面。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;
    use rusqlite::params;

    /// 事件只追加：dedupe_key 幂等；触发器拒绝 UPDATE / DELETE。
    /// （从 test_orchestration.rs 的巨型用例拆出；事件表语义不依赖任务存在，
    /// 故用 scope_id/task_id 缺省形态自包含。）
    #[test]
    fn task_events_are_append_only_and_deduped() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();

        let seq = store
            .append_task_event(TaskEventInput {
                project_id: "default",
                scope_id: None,
                task_id: None,
                kind: "task.verified",
                category: "terminal",
                message: "任务通过",
                payload: None,
                dedupe_key: Some("task-verified-1"),
            })
            .unwrap();
        assert!(seq.is_some());
        let dup = store
            .append_task_event(TaskEventInput {
                project_id: "default",
                scope_id: None,
                task_id: None,
                kind: "task.verified",
                category: "terminal",
                message: "任务通过（重复）",
                payload: None,
                dedupe_key: Some("task-verified-1"),
            })
            .unwrap();
        assert_eq!(dup, None, "同 dedupe_key 的事件应幂等丢弃");

        let conn = Connection::open(dir.join("apiarist.db")).unwrap();
        assert!(
            conn.execute(
                "UPDATE task_events SET message = 'x' WHERE seq = ?1",
                params![seq.unwrap()]
            )
            .is_err(),
            "触发器应拒绝改写事件"
        );
        assert!(conn.execute("DELETE FROM task_events", []).is_err());
        drop(conn);
    }

    #[test]
    fn list_task_events_filtered_by_category() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();

        store
            .append_task_event(TaskEventInput {
                project_id: "default",
                scope_id: None,
                task_id: None,
                kind: "task.verified",
                category: "terminal",
                message: "terminal event",
                payload: None,
                dedupe_key: None,
            })
            .unwrap();
        store
            .append_task_event(TaskEventInput {
                project_id: "default",
                scope_id: None,
                task_id: None,
                kind: "scope.created",
                category: "control",
                message: "control event",
                payload: None,
                dedupe_key: None,
            })
            .unwrap();
        store
            .append_task_event(TaskEventInput {
                project_id: "default",
                scope_id: None,
                task_id: None,
                kind: "tick",
                category: "scheduler",
                message: "scheduler event",
                payload: None,
                dedupe_key: None,
            })
            .unwrap();

        let terminal = store
            .list_task_events_filtered("default", 100, Some("terminal"))
            .unwrap();
        assert_eq!(terminal.len(), 1);
        assert_eq!(terminal[0].category, "terminal");

        let control = store
            .list_task_events_filtered("default", 100, Some("control"))
            .unwrap();
        assert_eq!(control.len(), 1);

        let all = store
            .list_task_events_filtered("default", 100, None)
            .unwrap();
        assert_eq!(all.len(), 3);
        assert_eq!(
            all.len(),
            store.list_task_events("default", 100).unwrap().len()
        );

        let err = store
            .list_task_events_filtered("default", 100, Some("nope"))
            .unwrap_err();
        assert!(err.to_string().contains("非法事件分类"));
    }
}
