//! worker 工具循环验收的共用夹具：临时库 + 假服务端 + worker 构造 + 审计读取。
//!
//! 抽出来的理由是行数：验收用例按主题分成 `main.rs`（工具面与审计）与
//! `looping.rs`（活性判定），夹具两边都要用。

use std::sync::Arc;

use apiarist_core::models::ModelManager;
use apiarist_core::permission::Broker;
use apiarist_core::state::{AuditFilter, SessionRow, Store};
use apiarist_core::worker::LlmWorker;

use crate::fakes::FakeProvider;

/// 临时库 + 会话（预绑工作目录，ensure_session_dir 短路，不碰真实 data_dir）。
///
/// 状态库放 `dir/state/` 子目录：交付目录（=dir，会话工作目录）与数据目录分离，
/// 贴近生产形状——否则 apiarist.db* 会被 completion_evidence 扫成交付文件，
/// 「空交付」路径在测试里永远走不到。
pub async fn setup(script: Vec<String>) -> (Arc<Store>, FakeProvider, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("apiarist-d2-it-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(dir.join("state")).unwrap();
    let store = Arc::new(Store::open(&dir.join("state/apiarist.db")).unwrap());
    store.ensure_default_project().unwrap();
    let provider = FakeProvider::start(script).await;
    (store, provider, dir)
}

/// 假端点 + worker + 一条预绑工作目录的 worker 子会话。
pub async fn run_worker(
    store: &Arc<Store>,
    provider: &FakeProvider,
    dir: &std::path::Path,
) -> (LlmWorker, SessionRow) {
    let models = Arc::new(ModelManager::new(store.clone()));
    models
        .upsert(
            "ep-fake",
            "假端点",
            &provider.base_url,
            None,
            &["fake-model".to_string()],
            true,
        )
        .unwrap();
    let broker = Arc::new(Broker::with_store(store.clone()));
    let mcp = Arc::new(apiarist_core::mcp::McpRegistry::with_store(
        vec![],
        broker.clone(),
        Some(store.clone()),
    ));
    let worker = LlmWorker::new(apiarist_core::agent::AgentRuntime::new(
        store.clone(),
        models,
        broker,
        mcp,
        apiarist_core::agent::ProviderOverrides::default(),
    ));
    let session = store
        .create_session(
            "worker: 读文件并交付",
            None,
            None,
            Some(&dir.to_string_lossy()),
            None,
            "worker",
        )
        .unwrap();
    (worker, session)
}

/// 审计表全量读取（验收都在 50 条以内）。
pub fn audits(store: &Store) -> Vec<apiarist_core::state::AuditRow> {
    store
        .list_audit_events(&AuditFilter {
            limit: 50,
            ..Default::default()
        })
        .unwrap()
}
