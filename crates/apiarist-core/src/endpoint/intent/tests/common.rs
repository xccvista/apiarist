//! intent 测试公共设施：临时库、只为走通拼装而存在的假 App、接入前基线与帧收集。

use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::{mpsc, watch};

use super::super::mechanism;
use crate::endpoint::{App, AppConfig};
use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::orchestrator::Orchestrator;
use crate::permission::Broker;
use crate::state::Store;

/// 关闭态 / 短路时的**期望值**：按布局不变量（B2FU2）复算——编排摘要在前，
/// 命令贡献点恒在末位（行业包摘要在测试夹具里取不到包，原样透传不计）。
pub(super) fn legacy_system(app: &App, extra: Option<&str>) -> String {
    let base = crate::capability::append_orch_summary(app.config.system_prompt.clone());
    match extra {
        Some(x) => format!("{base}\n\n{x}"),
        None => base,
    }
}

/// 能力开启时的**期望值**：基线 + 常驻机制段（不含任何判定结论）；
/// 机制段在命令贡献点**之前**——可变段不得挤到稳定段前面。
pub(super) fn enabled_system(app: &App, extra: Option<&str>) -> String {
    let base = mechanism::append_mechanism(crate::capability::append_orch_summary(
        app.config.system_prompt.clone(),
    ));
    match extra {
        Some(x) => format!("{base}\n\n{x}"),
        None => base,
    }
}

pub(super) fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("apiarist-intent-{tag}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

pub(super) fn setup() -> (Arc<Store>, PathBuf) {
    let dir = temp_dir("db");
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    store.ensure_default_project().unwrap();
    (store, dir)
}

/// 只为走到 `compose_turn_system` 而存在：不建端点、不连 MCP、不 spawn 编排。
pub(super) fn test_app(store: &Arc<Store>) -> Arc<App> {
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
    // worker 与主会话共用同一个 runtime：编排后端从这里取执行依赖。
    let orch = Orchestrator::with_workers(store.clone(), runtime.clone());
    Arc::new(App {
        store: store.clone(),
        orch,
        models: models.clone(),
        config: AppConfig::default(),
        token: "test".into(),
        runs: std::sync::Mutex::new(std::collections::HashMap::new()),
        broker: broker.clone(),
        mcp: mcp.clone(),
        shutdown: shutdown_tx,
        runtime,
    })
}

pub(super) fn drain(out_rx: &mut mpsc::Receiver<String>) -> Vec<String> {
    let mut frames = Vec::new();
    while let Ok(f) = out_rx.try_recv() {
        frames.push(f);
    }
    frames
}
