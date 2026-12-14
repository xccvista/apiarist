//! 状态库测试：orchestration 子任务创建校验（kind / command / 父会话约束）。
//! 与 test_orchestration.rs（生命周期主链）分片；事件面见 test_orchestration_events.rs。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;

    #[test]
    fn command_task_kind_roundtrip_and_validation() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        let scope = store
            .create_scope(ScopeInput {
                isolation: "none",
                project_id: "default",
                name: "命令编排",
                mode: "fanout",
                join_semantics: "all",
                max_tasks: 3,
                concurrency: 1,
                budget: &serde_json::json!({}),
                source: "manual",
                notify_session: None,
            })
            .unwrap();

        let t = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "下载文件",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "command",
                command: Some("curl -o f https://x"),
            })
            .unwrap();
        assert_eq!(t.kind, "command");
        assert_eq!(t.command.as_deref(), Some("curl -o f https://x"));

        // 非法 kind / 缺命令文本都拒绝；llm 子任务的 command 不落库。
        let err = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "x",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "tool",
                command: None,
            })
            .unwrap_err()
            .to_string();
        assert!(err.contains("非法的任务执行方式"), "实际错误：{err}");
        let err = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "x",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "command",
                command: None,
            })
            .unwrap_err()
            .to_string();
        assert!(err.contains("必须提供 command 命令文本"), "实际错误：{err}");
        let err = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "x",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "command",
                command: Some("   "),
            })
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("必须提供 command 命令文本"),
            "纯空白命令应等同缺失，实际错误：{err}"
        );
        let t2 = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "模型任务",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: Some("ignored"),
            })
            .unwrap();
        assert_eq!(t2.kind, "llm");
        assert_eq!(t2.command, None);
    }

    #[test]
    fn parent_session_id_requires_session_source() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        let scope = store
            .create_scope(ScopeInput {
                isolation: "none",
                project_id: "default",
                name: "UI 编排",
                mode: "fanout",
                join_semantics: "all",
                max_tasks: 2,
                concurrency: 1,
                budget: &serde_json::json!({}),
                source: "manual",
                notify_session: None,
            })
            .unwrap();
        // UI/CLI 创建的编排禁止挂父会话：否则 notify 会把进度误发进无关会话（C4）。
        let err = store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "带父会话",
                description: None,
                model: None,
                role: None,
                parent_session_id: Some("sess-x"),
                kind: "llm",
                command: None,
            })
            .expect_err("manual 编排挂父会话应被拒");
        assert!(
            err.to_string().contains("父会话"),
            "错误文案应说明父会话约束，实际：{err}"
        );
        assert!(store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: "无父会话",
                description: None,
                model: None,
                role: None,
                parent_session_id: None,
                kind: "llm",
                command: None,
            })
            .is_ok());
        // 会话创建的编排可正常挂父会话（通知回写通道的正路径）。
        let sc = store
            .create_scope(ScopeInput {
                isolation: "none",
                project_id: "default",
                name: "会话编排",
                mode: "fanout",
                join_semantics: "all",
                max_tasks: 2,
                concurrency: 1,
                budget: &serde_json::json!({}),
                source: "session",
                notify_session: None,
            })
            .unwrap();
        assert!(store
            .create_task(TaskInput {
                scope_id: &sc.id,
                title: "带父会话",
                description: None,
                model: None,
                role: None,
                parent_session_id: Some("sess-x"),
                kind: "llm",
                command: None,
            })
            .is_ok());
    }
}
