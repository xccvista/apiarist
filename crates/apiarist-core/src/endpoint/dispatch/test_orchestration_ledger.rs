//! dispatch 测试：orchestration/ledger/append|list|close（D2）。

use std::sync::Arc;

use serde_json::{json, Value};
use tokio::sync::watch;

use super::orchestration_ledger::dispatch_orchestration_ledger;
use super::UNHANDLED;
use crate::endpoint::{App, AppConfig};
use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::orchestrator::Orchestrator;
use crate::permission::Broker;
use crate::state::Store;

/// 只为走通 dispatch 而存在的最小 App（照 test_knowledge_verdict.rs 的构造）。
fn test_app() -> (Arc<App>, crate::testkit::TempDir) {
    let dir = crate::testkit::temp_dir("orch-ledger");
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
async fn ledger_append_and_list_roundtrip_in_seq_order() {
    // D2-T7：append 落库后 list 按 seq 回全部活跃条目。
    let (app, _dir) = test_app();
    let frame = dispatch_orchestration_ledger(
        &app,
        "orchestration/ledger/append",
        &json!({ "scopeId": "s1", "kind": "constraint", "content": "只用 anyhow" }),
        json!(1),
    )
    .await;
    let v: Value = serde_json::from_str(&frame).unwrap();
    assert!(v.get("error").is_none(), "{frame}");
    assert_eq!(v["result"]["entry"]["seq"], 1);
    dispatch_orchestration_ledger(
        &app,
        "orchestration/ledger/append",
        &json!({ "scopeId": "s1", "kind": "correction", "content": "字段名不改" }),
        json!(2),
    )
    .await;
    let frame2 = dispatch_orchestration_ledger(
        &app,
        "orchestration/ledger/list",
        &json!({ "scopeId": "s1" }),
        json!(3),
    )
    .await;
    let v2: Value = serde_json::from_str(&frame2).unwrap();
    assert!(v2.get("error").is_none(), "{frame2}");
    let items = v2["result"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["content"], "只用 anyhow");
    assert_eq!(items[1]["content"], "字段名不改");
}

#[tokio::test]
async fn ledger_close_removes_entry_from_active_list() {
    // D2-T8：close 后该条不再出现在 list；重复 close 报「已不在活跃态」。
    let (app, _dir) = test_app();
    let frame = dispatch_orchestration_ledger(
        &app,
        "orchestration/ledger/append",
        &json!({ "scopeId": "s1", "kind": "open_question", "content": "口径未定" }),
        json!(1),
    )
    .await;
    let v: Value = serde_json::from_str(&frame).unwrap();
    let entry_id = v["result"]["entry"]["id"].as_str().unwrap().to_string();
    let closed = dispatch_orchestration_ledger(
        &app,
        "orchestration/ledger/close",
        &json!({ "id": entry_id, "reason": "已裁定" }),
        json!(2),
    )
    .await;
    let vc: Value = serde_json::from_str(&closed).unwrap();
    assert_eq!(vc["result"]["closed"], true, "{closed}");
    let frame2 = dispatch_orchestration_ledger(
        &app,
        "orchestration/ledger/list",
        &json!({ "scopeId": "s1" }),
        json!(3),
    )
    .await;
    let v2: Value = serde_json::from_str(&frame2).unwrap();
    assert_eq!(v2["result"]["items"].as_array().unwrap().len(), 0);
    let again = dispatch_orchestration_ledger(
        &app,
        "orchestration/ledger/close",
        &json!({ "id": entry_id, "reason": "重复关账" }),
        json!(4),
    )
    .await;
    let va: Value = serde_json::from_str(&again).unwrap();
    assert!(
        va["error"]["message"]
            .as_str()
            .unwrap()
            .contains("不在活跃态"),
        "{again}"
    );
}

#[tokio::test]
async fn ledger_rejects_unknown_kind_and_passes_other_methods_through() {
    // D2-T9：词表外 kind 报错不落库；非本域方法 UNHANDLED 透传。
    let (app, _dir) = test_app();
    let frame = dispatch_orchestration_ledger(
        &app,
        "orchestration/ledger/append",
        &json!({ "scopeId": "s1", "kind": "rumor", "content": "x" }),
        json!(1),
    )
    .await;
    let v: Value = serde_json::from_str(&frame).unwrap();
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("账本条目类型取值"),
        "{frame}"
    );
    let un = dispatch_orchestration_ledger(&app, "orchestration/other", &json!({}), json!(2)).await;
    assert_eq!(un, UNHANDLED);
}
