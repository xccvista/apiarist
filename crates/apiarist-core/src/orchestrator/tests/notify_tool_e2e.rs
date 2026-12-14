//! C4 端到端回归：orch_create 工具建编排 → 子任务终态 → 父会话收到进度通知。

use super::setup;
use crate::orchestrator::Orchestrator;
use crate::permission::Broker;
use crate::state::TaskEventInput;
use crate::tools::{orch, Sandbox, ToolEnv};
use serde_json::json;
use tokio::sync::mpsc;

#[test]
fn orch_create_tool_notifies_parent_session_end_to_end() {
    let (store, dir) = setup();

    let session = store
        .create_session("端到端会话", None, None, None, Some("default"), "main")
        .unwrap();

    let broker = Broker::new();
    let (out_tx, _rx) = mpsc::channel(1);

    let out = {
        let env = ToolEnv {
            session_id: session.id.as_str(),
            working_dir: dir.to_path_buf(),
            sandbox: Sandbox {
                workspaces_root: dir.join("ws"),
                session_dirs: vec![],
                trash_root: dir.join("trash"),
            },
            broker: &broker,
            out_tx: &out_tx,
            store: store.as_ref(),
            mcp: None,
            audit_only: false,
            orch_task_id: None,
            orch_scope_id: None,
        };
        orch::execute(
            &env,
            "orch_create",
            &json!({"name": "端到端编排", "tasks": ["写周报"]}),
        )
        .expect("应命中编排工具分派")
        .expect("orch_create 应成功")
    };
    assert!(
        out.ok,
        "orch_create 应返回 ok=true，实际输出：{}",
        out.output
    );

    let scopes = store.list_scopes("default", false).unwrap();
    assert_eq!(scopes.len(), 1, "orch_create 应创建一个编排");
    let scope = &scopes[0];
    assert_eq!(
        scope.source, "session",
        "工具创建的编排 source 应为 session"
    );

    let tasks = store
        .list_tasks("default", Some(scope.id.as_str()))
        .unwrap();
    assert_eq!(tasks.len(), 1, "orch_create 应创建一个子任务");
    let task = &tasks[0];
    assert_eq!(
        task.parent_session_id.as_deref(),
        Some(session.id.as_str()),
        "子任务应挂到父会话"
    );

    let orch = Orchestrator::new(store.clone());
    orch.drain_parent_notifications();

    store
        .finish_task(task.id.as_str(), "verified", None)
        .unwrap();
    store
        .append_task_event(TaskEventInput {
            project_id: "default",
            scope_id: Some(scope.id.as_str()),
            task_id: Some(task.id.as_str()),
            kind: "task.verified",
            category: "terminal",
            message: "验证通过",
            payload: None,
            dedupe_key: None,
        })
        .unwrap();

    orch.drain_parent_notifications();

    let msgs = store.list_messages(session.id.as_str(), None).unwrap();
    assert!(
        msgs.iter()
            .any(|m| m.kind == "system" && m.content.contains("编排进度")),
        "父会话应收到编排进度通知，实际消息：{:?}",
        msgs.iter()
            .map(|m| (&m.kind, &m.content))
            .collect::<Vec<_>>()
    );
    let notify = msgs
        .iter()
        .find(|m| m.kind == "system" && m.content.contains("编排进度"))
        .expect("已确认存在编排进度通知");
    assert!(
        notify.content.contains("端到端编排")
            && notify.content.contains("写周报")
            && notify.content.contains("已验证"),
        "通知内容应包含编排名、子任务标题与中文状态，实际：{}",
        notify.content
    );
}
