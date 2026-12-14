//! dispatch 测试：knowledge/verdict/decide 与 verdict/list（T6）。

use std::sync::Arc;

use serde_json::{json, Value};
use tokio::sync::watch;

use super::knowledge_verdict::dispatch_knowledge_verdict;
use super::UNHANDLED;
use crate::endpoint::{App, AppConfig};
use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::orchestrator::Orchestrator;
use crate::permission::Broker;
use crate::state::Store;

/// 只为走通 dispatch 而存在的最小 App（照 intent/tests/common.rs 的构造）。
fn test_app(store: Arc<Store>) -> Arc<App> {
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
    Arc::new(App {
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
    })
}

struct Fixture {
    dir: std::path::PathBuf,
    app: Arc<App>,
    card_id: String,
    asset_id: String,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

/// fixture：默认项目 + 需求 + 源 + 锁定快照 + finalized 卡 + 已冻结 hash 的资产。
fn fixture() -> Fixture {
    let dir = std::env::temp_dir().join(format!("apiarist-kv-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    store.ensure_default_project().unwrap();
    let spec = store.create_spec("default", "需求 A").unwrap();
    crate::knowledge::create_source(&store, "default", &spec.id, "a.md", None, "x").unwrap();
    let snap = crate::knowledge::lock(&store, "default", &spec.id, "tester", None, false).unwrap();
    let card =
        crate::knowledge::add_card(&store, &snap.id, "结论", "正文", "finalized", None).unwrap();
    let asset = store
        .create_asset(crate::state::AssetInput {
            project_id: "default",
            session_id: None,
            name: "exp.py",
            path: "/tmp/exp.py",
            kind: "code",
            purpose: Some("证据"),
            state: "artifact",
            size: 10,
            content_hash: Some("sha256:abc"),
            origin: "manual",
        })
        .unwrap();
    let app = test_app(store);
    Fixture {
        dir,
        app,
        card_id: card.id,
        asset_id: asset.id,
    }
}

#[tokio::test]
async fn verdict_decide_and_list_roundtrip() {
    let f = fixture();
    let frame = dispatch_knowledge_verdict(
        &f.app,
        "knowledge/verdict/decide",
        &json!({
            "cardId": f.card_id,
            "status": "confirmed",
            "evidenceAsset": f.asset_id,
        }),
        json!(1),
    )
    .await;
    let v: Value = serde_json::from_str(&frame).unwrap();
    assert!(v.get("error").is_none(), "{frame}");
    assert_eq!(v["result"]["verdict"]["status"], "confirmed");
    let frame2 = dispatch_knowledge_verdict(
        &f.app,
        "knowledge/verdict/list",
        &json!({ "projectId": "default" }),
        json!(2),
    )
    .await;
    let v2: Value = serde_json::from_str(&frame2).unwrap();
    assert!(v2.get("error").is_none(), "{frame2}");
    let items = v2["result"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0]["effectiveStatus"], "Confirmed");
}

#[tokio::test]
async fn verdict_decide_ignores_client_decided_by() {
    let f = fixture();
    // D-3：入参 decidedBy 不被读取——客户端伪造任何值，内核仍固定写 "user"。
    let frame = dispatch_knowledge_verdict(
        &f.app,
        "knowledge/verdict/decide",
        &json!({
            "cardId": f.card_id,
            "status": "confirmed",
            "evidenceAsset": f.asset_id,
            "decidedBy": "kernel",
        }),
        json!(1),
    )
    .await;
    let v: Value = serde_json::from_str(&frame).unwrap();
    assert_eq!(v["result"]["verdict"]["decided_by"], "user");
}

#[tokio::test]
async fn verdict_missing_evidence_is_error_and_other_methods_unhandled() {
    let f = fixture();
    let frame = dispatch_knowledge_verdict(
        &f.app,
        "knowledge/verdict/decide",
        &json!({ "cardId": f.card_id, "status": "confirmed" }),
        json!(1),
    )
    .await;
    let v: Value = serde_json::from_str(&frame).unwrap();
    assert!(
        v["error"]["message"]
            .as_str()
            .unwrap()
            .contains("必须提供证据资产"),
        "{frame}"
    );
    // 非本域方法 → UNHANDLED 透传。
    let un = dispatch_knowledge_verdict(&f.app, "knowledge/other", &json!({}), json!(2)).await;
    assert_eq!(un, UNHANDLED);
}
