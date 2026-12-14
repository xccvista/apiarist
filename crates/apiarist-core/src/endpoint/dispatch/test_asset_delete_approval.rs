//! dispatch 测试：asset/delete 强制走审批（缺口 #2）。

use std::sync::Arc;

use serde_json::{json, Value};
use tokio::sync::watch;

use super::asset::dispatch_asset_1;
use crate::endpoint::{App, AppConfig};
use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::orchestrator::Orchestrator;
use crate::permission::Broker;
use crate::state::Store;

struct Fixture {
    dir: std::path::PathBuf,
    app: Arc<App>,
    asset_id: String,
    asset_path: String,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.dir).ok();
    }
}

/// fixture：默认项目 + 一个真实落盘的文本资产（scratch）。
fn fixture_with_asset(body: &str) -> Fixture {
    let dir =
        std::env::temp_dir().join(format!("apiarist-asset-dispatch-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("note.txt");
    std::fs::write(&file, body).unwrap();
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    store.ensure_default_project().unwrap();
    let asset = crate::assets::register(
        &store,
        "default",
        None,
        file.to_str().unwrap(),
        None,
        None,
        false,
    )
    .unwrap();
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
    Fixture {
        dir,
        app,
        asset_id: asset.id.clone(),
        asset_path: asset.path.clone(),
    }
}

fn parse(frame: &str) -> Value {
    serde_json::from_str(frame).unwrap()
}

#[tokio::test]
async fn delete_without_force_registers_inbox_request_and_keeps_file() {
    let f = fixture_with_asset("payload");
    let frame = dispatch_asset_1(
        &f.app,
        "asset/delete",
        &json!({ "assetId": f.asset_id }),
        json!(1),
    )
    .await;
    let v = parse(&frame);
    assert!(v.get("error").is_none(), "{frame}");
    assert_eq!(v["result"]["item"]["payload"]["action"], "asset.delete");
    assert_eq!(v["result"]["item"]["state"], "pending");
    assert!(
        std::path::Path::new(&f.asset_path).exists(),
        "申请阶段不得动文件"
    );
    assert_eq!(
        f.app.store.get_asset(&f.asset_id).unwrap().unwrap().state,
        "scratch"
    );
}

#[tokio::test]
async fn delete_with_force_bypasses_approval_and_audits_bypass() {
    let f = fixture_with_asset("payload");
    let frame = dispatch_asset_1(
        &f.app,
        "asset/delete",
        &json!({ "assetId": f.asset_id, "force": true }),
        json!(1),
    )
    .await;
    let v = parse(&frame);
    assert!(v.get("error").is_none(), "{frame}");
    assert_eq!(v["result"]["asset"]["state"], "deleted");
    assert_eq!(v["result"]["approval"], "bypassed");
    assert!(!std::path::Path::new(&f.asset_path).exists());
    let audits = f
        .app
        .store
        .list_audit_events(&crate::state::AuditFilter {
            session_id: None,
            action: Some("asset.delete.bypass"),
            query: None,
            limit: 10,
            offset: 0,
        })
        .unwrap();
    assert_eq!(audits.len(), 1, "force 旁路必须留下审计");
}
