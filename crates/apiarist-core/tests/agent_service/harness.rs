//! 测试基座：内存内真实内核 WS 服务与公共辅助；子模块提供假 Provider 与知识夹具。

pub use super::knowledge_seed::*;
pub use super::mock_provider::*;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use apiarist_core::agent::{AgentRuntime, ProviderOverrides};
use apiarist_core::agent_service::{AgentService, ModelsConfig, PolicyConfig, ServiceConfig};
use apiarist_core::client::Client;
use apiarist_core::endpoint::{ws_handler, App, AppConfig};
use apiarist_core::mcp::McpRegistry;
use apiarist_core::models::ModelManager;
use apiarist_core::orchestrator::Orchestrator;
use apiarist_core::permission::Broker;
use apiarist_core::state::Store;
use axum::Router;
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::sync::watch;

pub const LOCAL_MODEL: &str = "mock-local";
pub const REMOTE_MODEL: &str = "mock-remote";
pub const KEEP_TEXT: &str = "接口必须返回 JSON 且错误码稳定";
pub const REVOKED_TEXT: &str = "旧约定：接口返回纯文本";

pub struct Kernel {
    pub port: u16,
    pub token: String,
    pub store: Arc<Store>,
    pub root: PathBuf,
    shutdown: watch::Sender<bool>,
}

impl Drop for Kernel {
    fn drop(&mut self) {
        let _ = self.shutdown.send(true);
    }
}

pub async fn spawn_kernel() -> Kernel {
    let root = std::env::temp_dir().join(format!("apiarist-agent-svc-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join("ws-alpha")).expect("建项目目录");
    std::fs::create_dir_all(root.join("ws-beta")).expect("建项目目录");
    let store = Arc::new(Store::open(&root.join("state.db")).expect("打开状态库"));
    let _ = apiarist_core::industry::ensure_builtin_pack(&store);
    let models = Arc::new(ModelManager::new(store.clone()));
    let broker = Arc::new(Broker::with_store(store.clone()));
    let mcp = Arc::new(McpRegistry::new(Vec::new(), broker.clone()));
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let runtime = AgentRuntime::new(
        store.clone(),
        models.clone(),
        broker.clone(),
        mcp.clone(),
        ProviderOverrides {
            windows: std::collections::HashMap::from([("local-mock".to_string(), 131_072u32)]),
            ..ProviderOverrides::default()
        },
    );
    let orch = Orchestrator::with_workers(store.clone(), runtime.clone());
    let app = Arc::new(App {
        store: store.clone(),
        models: models.clone(),
        config: AppConfig::default(),
        token: "agent-svc-token".into(),
        runs: Mutex::new(std::collections::HashMap::new()),
        broker: broker.clone(),
        mcp,
        shutdown: shutdown_tx.clone(),
        runtime,
        orch: orch.clone(),
    });
    let router = Router::new()
        .route("/ws", axum::routing::any(ws_handler))
        .with_state(app);
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定内核端口");
    let port = listener.local_addr().expect("读取内核端口").port();
    orch.spawn(shutdown_rx);
    tokio::spawn(async move {
        axum::serve(listener, router).await.ok();
    });
    Kernel {
        port,
        token: "agent-svc-token".into(),
        store,
        root,
        shutdown: shutdown_tx,
    }
}

pub async fn raw_client(kernel: &Kernel) -> Client {
    Client::connect_endpoint(kernel.port, &kernel.token)
        .await
        .expect("连接测试内核")
}

/// 通过真实 RPC 创建项目并登记本地/远端两个模型端点（各自指向独立 mock Provider）。
pub async fn seed_kernel(
    kernel: &Kernel,
    local_mock: &MockProvider,
    cloud_mock: &MockProvider,
) -> (String, String) {
    let mut c = raw_client(kernel).await;
    let alpha = c
        .call(
            "project/create",
            json!({"name": "alpha", "rootDir": kernel.root.join("ws-alpha").to_string_lossy()}),
            |_| {},
        )
        .await
        .expect("创建项目 alpha");
    let beta = c
        .call(
            "project/create",
            json!({"name": "beta", "rootDir": kernel.root.join("ws-beta").to_string_lossy()}),
            |_| {},
        )
        .await
        .expect("创建项目 beta");
    let url = format!("http://127.0.0.1:{}/v1", local_mock.port);
    let cloud_url = format!("http://127.0.0.1:{}/v1", cloud_mock.port);
    c.call(
        "_apiarist/model/add",
        json!({
            "id": "local-mock", "name": "本地 mock", "baseUrl": url,
            "apiKey": null, "models": [LOCAL_MODEL], "makeDefault": true
        }),
        |_| {},
    )
    .await
    .expect("登记本地模型端点");
    c.call(
        "_apiarist/model/add",
        json!({
            "id": "cloud-mock", "name": "云端 mock", "baseUrl": cloud_url,
            "apiKey": null, "models": [REMOTE_MODEL], "makeDefault": false
        }),
        |_| {},
    )
    .await
    .expect("登记远端模型端点");
    let pid = |r: &Value| r["project"]["id"].as_str().expect("project id").to_string();
    (pid(&alpha), pid(&beta))
}

pub fn base_config(project: &str, journal: PathBuf) -> ServiceConfig {
    ServiceConfig {
        version: 1,
        caller_id: "external-test".into(),
        policy: PolicyConfig {
            allowed_projects: vec![project.to_string()],
            allow_task_submit: true,
            allow_task_control: true,
            allow_knowledge_query: true,
            allow_knowledge_propose: true,
            allow_explicit_model: true,
            require_local_only: false,
            max_tasks_per_workflow: 3,
            max_concurrency: 2,
            max_open_workflows_per_project: 8,
            ..PolicyConfig::default()
        },
        models: ModelsConfig {
            local_endpoints: vec!["local-mock".into()],
            visible_endpoints: Vec::new(),
        },
        knowledge: Default::default(),
        journal_dir: Some(journal),
    }
}

pub async fn service(kernel: &Kernel, config: ServiceConfig) -> AgentService {
    AgentService::connect_endpoint(config, kernel.port, &kernel.token)
        .await
        .expect("连接测试服务")
}

pub async fn call(
    svc: &mut AgentService,
    tool: &str,
    args: Value,
) -> Result<Value, apiarist_core::agent_service::ServiceError> {
    svc.dispatch(tool, args).await
}

/// 统计项目内在内核可见的编排数量（含已删除，用于断言「拒绝不产生副作用」）。
pub async fn scope_count(kernel: &Kernel, project: &str) -> usize {
    let res = raw_client(kernel)
        .await
        .call(
            "orchestration/scope/list",
            json!({"projectId": project, "includeDeleted": true}),
            |_| {},
        )
        .await
        .expect("列 scope");
    res["scopes"].as_array().map(Vec::len).unwrap_or(0)
}

/// 幂等日志文件名用的 sha256 十六进制摘要（测试手工构造日志记录时复刻生产口径）。
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// 找到目录里唯一的 json 日志文件（测试模拟掉电时改写它）。
pub fn single_journal_file(dir: &std::path::Path) -> PathBuf {
    std::fs::read_dir(dir)
        .expect("日志目录")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .find(|p| p.extension().is_some_and(|x| x == "json"))
        .expect("应有幂等日志文件")
}

pub async fn wait_terminal(
    svc: &mut AgentService,
    project: &str,
    workflow: &str,
    timeout_ms: u64,
) -> Value {
    let start = std::time::Instant::now();
    loop {
        let got = call(
            svc,
            "apiarist_task_status",
            json!({"projectId": project, "workflowId": workflow}),
        )
        .await
        .expect("查询任务状态");
        if got["allTerminal"] == json!(true) && got["workflowTerminal"] == json!(true) {
            return got;
        }
        if start.elapsed().as_millis() > timeout_ms as u128 {
            panic!("等待任务终态超时，最后状态: {got}");
        }
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    }
}

/// 给内核 raw RPC 手工建的历史编排补一份已完成的提交回执：让写操作归属校验
/// （`ensure_workflow_owned`）与重试的约束读取命中同一份记录。回执不含 `localOnly`
/// 字段，重试预检会按「约束未知」处理。
pub fn seed_submit_ownership(
    journal_dir: &std::path::Path,
    caller: &str,
    project_id: &str,
    workflow_id: &str,
) {
    std::fs::create_dir_all(journal_dir).expect("建夹具日志目录");
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    let record = json!({
        "tool": "apiarist_task_submit",
        "projectId": project_id,
        "requestHash": "seed-ownership",
        "caller": caller,
        "state": "done",
        "response": {"workflowId": workflow_id},
        "createdAtMs": now,
        "updatedAtMs": now,
    });
    let path = journal_dir.join(format!("{}.json", sha256_hex(workflow_id.as_bytes())));
    std::fs::write(
        &path,
        serde_json::to_string(&record).expect("序列化夹具记录"),
    )
    .expect("写夹具记录");
}
