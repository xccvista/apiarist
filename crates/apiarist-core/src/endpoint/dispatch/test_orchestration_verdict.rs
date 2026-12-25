//! ADR 0041 D5：`orchestration/task/verdict` 状态前提、override 审计与 failed 人工兜底（VT-14 / VT-18 / VT-19）。

use std::sync::Arc;

use serde_json::{json, Value};
use tokio::sync::watch;

use super::orchestration_status::dispatch_orchestration_status;
use crate::endpoint::{App, AppConfig};
use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::orchestrator::Orchestrator;
use crate::permission::Broker;
use crate::state::{ScopeInput, Store, TaskInput};

fn test_app() -> (Arc<App>, crate::testkit::TempDir) {
    let dir = crate::testkit::temp_dir("orch-verdict");
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    store.ensure_default_project().unwrap();
    let models = Arc::new(ModelManager::new(store.clone()));
    let broker = Arc::new(Broker::with_store(store.clone()));
    let mcp = Arc::new(McpRegistry::with_store(
        vec![],
        broker.clone(),
        Some(store.clone()),
    ));
    let (shutdown_tx, _shutdown_rx) = watch::channel(false);
    let runtime = crate::agent::AgentRuntime::new(
        store.clone(),
        models.clone(),
        broker.clone(),
        mcp.clone(),
        crate::agent::ProviderOverrides::default(),
    );
    let orch = Orchestrator::with_workers(store.clone(), runtime.clone());
    let app = Arc::new(App {
        store,
        orch,
        models,
        config: AppConfig::default(),
        token: "test".into(),
        runs: std::sync::Mutex::new(std::collections::HashMap::new()),
        broker,
        mcp,
        shutdown: shutdown_tx,
        runtime,
    });
    (app, dir)
}

fn make_scope(app: &App) -> String {
    app.store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "裁决前提测试编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 5,
            concurrency: 2,
            budget: &json!({}),
            source: "manual",
            notify_session: None,
        })
        .unwrap()
        .id
}

fn make_task(app: &App, sid: &str, title: &str) -> String {
    app.store
        .create_task(TaskInput {
            scope_id: sid,
            title,
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap()
        .id
}

fn move_to_verifying(app: &App, id: &str) {
    app.store
        .start_task(id, chrono::Utc::now().timestamp_millis() + 60_000, 60_000)
        .unwrap();
    assert!(
        app.store
            .submit_claim(
                id,
                &json!({"status": "succeeded"}),
                &json!([{"kind": "file"}])
            )
            .unwrap(),
        "claim 提交应进入 verifying"
    );
    assert_eq!(app.store.get_task(id).unwrap().unwrap().status, "verifying");
}

async fn rpc_verdict(app: &Arc<App>, task_id: &str, verdict: &str, note: bool) -> Value {
    let mut params = json!({"taskId": task_id, "verdict": verdict, "actor": "human-test"});
    if note {
        params["note"] = json!("人工复核说明");
    }
    let frame =
        dispatch_orchestration_status(app, "orchestration/task/verdict", &params, json!(1)).await;
    serde_json::from_str(&frame).expect("响应为合法 JSON-RPC 帧")
}

fn status_of(app: &App, id: &str) -> String {
    app.store.get_task(id).unwrap().unwrap().status
}

#[tokio::test]
async fn verdict_verified_rejected_for_pending_running_and_stays_unchanged() {
    // Arrange
    let (app, _dir) = test_app();
    let sid = make_scope(&app);
    let pending = make_task(&app, &sid, "待启动任务");
    let running = make_task(&app, &sid, "执行中任务");
    app.store
        .start_task(
            &running,
            chrono::Utc::now().timestamp_millis() + 60_000,
            60_000,
        )
        .unwrap();

    // Act
    let r1 = rpc_verdict(&app, &pending, "verified", false).await;
    let r2 = rpc_verdict(&app, &running, "verified", true).await;

    // Assert
    for (body, expected_state) in [(&r1, "pending"), (&r2, "running")] {
        assert!(
            body.get("error").is_some(),
            "非 verifying 判 verified 必须报错: {body}"
        );
        let msg = body["error"]["message"].as_str().unwrap_or("");
        assert!(msg.contains("仅核对中"), "错误文案应说明状态前提: {msg}");
        assert!(msg.contains(expected_state), "错误文案带当前状态: {msg}");
    }
    assert_eq!(status_of(&app, &pending), "pending");
    assert_eq!(status_of(&app, &running), "running");
    let events = app.store.list_task_events("default", 100).unwrap();
    assert!(!events.iter().any(|e| e.kind == "task.verdict"));
    assert!(!events.iter().any(|e| e.kind == "task.verified"));
}

#[tokio::test]
async fn verdict_verified_from_verifying_succeeds_without_note_and_marks_override() {
    // Arrange：文档化路径（claim 提交 → verifying）进入核对中，不传 note。
    let (app, _dir) = test_app();
    let sid = make_scope(&app);
    let id = make_task(&app, &sid, "挂起后人工核实通过");
    move_to_verifying(&app, &id);

    // Act
    let ok = rpc_verdict(&app, &id, "verified", false).await;

    // Assert
    assert!(
        ok.get("error").is_none(),
        "verifying 裁决 verified 应成功: {ok}"
    );
    assert_eq!(ok["result"]["task"]["status"], json!("verified"));
    assert_eq!(status_of(&app, &id), "verified");
    let events = app.store.list_task_events("default", 100).unwrap();
    let verdict_events: Vec<_> = events.iter().filter(|e| e.kind == "task.verdict").collect();
    assert_eq!(verdict_events.len(), 1);
    let payload = verdict_events[0].payload.as_ref().unwrap();
    assert_eq!(
        payload["override"],
        json!(true),
        "人工覆盖核对结论须显式留痕"
    );
    assert_eq!(payload["actor"], json!("human-test"));
    assert!(payload["note"].is_null(), "note 在 P-1 阶段允许缺省");

    // 重复裁决同一任务：幂等拒绝且不重复写事件。
    let again = rpc_verdict(&app, &id, "verified", false).await;
    assert_eq!(
        again["error"]["message"].as_str().unwrap_or(""),
        "任务已终态，不能重复裁决"
    );
    let after = app.store.list_task_events("default", 100).unwrap();
    assert_eq!(after.iter().filter(|e| e.kind == "task.verdict").count(), 1);
    assert_eq!(
        after.iter().filter(|e| e.kind == "task.verified").count(),
        0,
        "人工裁决只写 task.verdict 审计事件，不得冒充核对通过的 task.verified 事件"
    );
}

#[tokio::test]
async fn verdict_failed_allowed_from_pending_and_running_but_not_terminal() {
    // Arrange
    let (app, _dir) = test_app();
    let sid = make_scope(&app);
    let p = make_task(&app, &sid, "人工直接止损 pending");
    let r = make_task(&app, &sid, "人工直接止损 running");
    app.store
        .start_task(&r, chrono::Utc::now().timestamp_millis() + 60_000, 60_000)
        .unwrap();

    // Act
    let f1 = rpc_verdict(&app, &p, "failed", false).await;
    let f2 = rpc_verdict(&app, &r, "failed", false).await;
    let repeat_fail = rpc_verdict(&app, &p, "failed", false).await;
    let late_verify = rpc_verdict(&app, &p, "verified", false).await;

    // Assert
    assert_eq!(f1["result"]["task"]["status"], json!("failed"));
    assert_eq!(f2["result"]["task"]["status"], json!("failed"));
    assert_eq!(
        repeat_fail["error"]["message"].as_str().unwrap_or(""),
        "任务已终态，不能重复裁决"
    );
    assert_eq!(
        late_verify["error"]["message"].as_str().unwrap_or(""),
        "任务已终态，不能重复裁决"
    );
    assert_eq!(status_of(&app, &p), "failed");
    assert_eq!(status_of(&app, &r), "failed");
}
