//! 热重载测试夹具：真实 Store + 真实 HTTP 假 `/models` 服务。

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::routing::get;
use axum::{Json, Router};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::agent::{AgentRuntime, ProviderOverrides};
use crate::config::ApiaristConfig;
use crate::endpoint::{App, AppConfig};
use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::orchestrator::Orchestrator;
use crate::permission::Broker;
use crate::state::Store;

type Payload = Arc<Mutex<Value>>;

async fn models_handler(State(payload): State<Payload>) -> Json<Value> {
    Json(payload.lock().expect("锁未毒化").clone())
}

pub(super) struct ModelsServer {
    pub(super) port: u16,
}

pub(super) async fn spawn_models_server(payload: Value) -> ModelsServer {
    let state: Payload = Arc::new(Mutex::new(payload));
    let app = Router::new()
        .route("/v1/models", get(models_handler))
        .with_state(state);
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定假模型端口");
    let port = listener.local_addr().expect("读取假模型端口").port();
    tokio::spawn(async move {
        axum::serve(listener, app).await.ok();
    });
    ModelsServer { port }
}

pub(super) fn descriptors(ids: &[&str]) -> Value {
    let data: Vec<Value> = ids
        .iter()
        .map(|id| {
            json!({
                "id": id,
                "max_model_len": 32768,
                "capabilities": {"tools": true, "image": false}
            })
        })
        .collect();
    json!({ "data": data })
}

pub(super) fn test_app() -> (Arc<App>, crate::testkit::TempDir) {
    let dir = crate::testkit::temp_dir("config-reload");
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).expect("打开状态库"));
    store.ensure_default_project().expect("默认项目");
    let models = Arc::new(ModelManager::new(store.clone()));
    let broker = Arc::new(Broker::with_store(store.clone()));
    let mcp = Arc::new(McpRegistry::with_store(
        vec![],
        broker.clone(),
        Some(store.clone()),
    ));
    let (shutdown_tx, _shutdown_rx) = watch::channel(false);
    let runtime = AgentRuntime::new(
        store.clone(),
        models.clone(),
        broker.clone(),
        mcp.clone(),
        ProviderOverrides {
            windows: HashMap::from([("old-seed".to_string(), 32_768u32)]),
            ..ProviderOverrides::default()
        },
    );
    let orch = Orchestrator::with_workers(store.clone(), runtime.clone());
    let app = Arc::new(App {
        store,
        orch,
        models,
        config: AppConfig::default(),
        token: "test".into(),
        runs: Mutex::new(HashMap::new()),
        broker,
        mcp,
        shutdown: shutdown_tx,
        runtime,
    });
    (app, dir)
}

pub(super) fn parse_config(raw: &str) -> ApiaristConfig {
    let cfg: ApiaristConfig = toml::from_str(raw).expect("解析测试配置");
    cfg.validate().expect("校验测试配置");
    cfg
}
