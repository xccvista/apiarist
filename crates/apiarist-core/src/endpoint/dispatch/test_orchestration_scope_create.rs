//! dispatch 测试：`orchestration/scope/create` 返回前重读 scope 的任务计数。

use std::sync::Arc;

use serde_json::{json, Value};
use tokio::sync::watch;

use super::orchestration_scope_edit::dispatch_orchestration_scope_edit;
use crate::endpoint::{App, AppConfig};
use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::orchestrator::Orchestrator;
use crate::permission::Broker;
use crate::state::Store;

/// 只为走通 dispatch 而存在的最小 App（照 test_orchestration_ledger.rs 的构造）。
fn test_app() -> (Arc<App>, crate::testkit::TempDir) {
    let dir = crate::testkit::temp_dir("orch-scope-create");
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

#[tokio::test]
async fn scope_create_response_counts_created_tasks() {
    let (app, _dir) = test_app();
    let pid = app.store.ensure_default_project().unwrap().id;
    let frame = dispatch_orchestration_scope_edit(
        &app,
        "orchestration/scope/create",
        &json!({
            "projectId": pid,
            "name": "计数回归",
            "mode": "fanout",
            "joinSemantics": "all",
            "maxTasks": 2,
            "concurrency": 1,
            "isolation": "none",
            "tasks": [{ "title": "任务甲" }, { "title": "任务乙" }]
        }),
        json!(1),
    )
    .await;
    let v: Value = serde_json::from_str(&frame).expect("响应应为 JSON");
    assert!(v.get("error").is_none(), "{frame}");
    let scope = &v["result"]["scope"];
    assert_eq!(scope["task_total"], 2, "创建响应应反映已经落库的任务数");
    assert_eq!(scope["task_running"], 0, "未启动执行，运行中应为 0");
    assert_eq!(scope["task_terminal"], 0, "尚无终态任务");
    let scope_id = scope["id"].as_str().expect("scope id");
    let stored = app.store.list_tasks(&pid, Some(scope_id)).unwrap();
    assert_eq!(stored.len(), 2, "两个任务都应真实落库");
}
