//! D9 推送唤醒中继集成测试：假 provider + 真 `deliver_pending`。
//!
//! 覆盖验收四条：收敛凭据 → 会话真的起一轮且模型读到终态明细（主链）；
//! 会话忙时合并不起第二轮、空闲后补投；`orch.autoWake` 默认关只落 outbox；
//! 重启（新 Store 连接 + 新 App，内存态清零）后未投递行续投。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::post;
use axum::Router;
use apiarist_core::endpoint::{deliver_pending, App, AppConfig, RunHandle};
use apiarist_core::mcp::McpRegistry;
use apiarist_core::models::ModelManager;
use apiarist_core::orchestrator::Orchestrator;
use apiarist_core::permission::Broker;
use apiarist_core::state::{ScopeInput, Store, TaskInput};
use apiarist_core::sync_ext::MutexExt;
use serde_json::{json, Value};
use tokio::net::TcpListener;

/// 一次 SSE 响应体：正文 + finish_reason + `[DONE]`（缺终止标记会被判为上游掐断）。
fn sse(content: &str) -> String {
    let delta = json!({"choices": [{"index": 0, "delta": {"content": content}}]});
    let stop = json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]});
    format!("data: {delta}\n\ndata: {stop}\n\ndata: [DONE]\n\n")
}

/// 假 provider：记账每个请求体，固定回「收到」。
async fn chat_completions(
    State(seen): State<Arc<Mutex<Vec<Value>>>>,
    body: String,
) -> impl IntoResponse {
    let req: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    seen.lock_recover().push(req);
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/event-stream")],
        sse("收到"),
    )
}

async fn spawn_provider() -> (String, Arc<Mutex<Vec<Value>>>) {
    let seen: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let router = Router::new()
        .route("/v1/chat/completions", post(chat_completions))
        .with_state(seen.clone());
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定假 provider 端口");
    let addr = listener.local_addr().expect("读取假 provider 端口");
    tokio::spawn(async move {
        axum::serve(listener, router).await.ok();
    });
    (format!("http://{addr}/v1"), seen)
}

fn build_app(store: Arc<Store>) -> Arc<App> {
    let models = Arc::new(ModelManager::new(store.clone()));
    let broker = Arc::new(Broker::with_store(store.clone()));
    let mcp = Arc::new(McpRegistry::new(Vec::new(), broker.clone()));
    let (shutdown_tx, _shutdown_rx) = tokio::sync::watch::channel(false);
    Arc::new(App {
        store: store.clone(),
        models: models.clone(),
        config: AppConfig::default(),
        token: "test-token".into(),
        runs: std::sync::Mutex::new(std::collections::HashMap::new()),
        broker: broker.clone(),
        mcp: mcp.clone(),
        shutdown: shutdown_tx,
        // 端点级缓存等共用依赖收进 runtime；测试里不需要显式配置。
        runtime: apiarist_core::agent::AgentRuntime::new(
            store.clone(),
            models.clone(),
            broker.clone(),
            mcp.clone(),
            apiarist_core::agent::ProviderOverrides::default(),
        ),
        orch: Orchestrator::new(store),
    })
}

struct Harness {
    store: Arc<Store>,
    app: Arc<App>,
    seen: Arc<Mutex<Vec<Value>>>,
    session_id: String,
    root: PathBuf,
}

/// 临时库 + 假 provider + 绑定端点的收件人会话；`auto_wake` 控制全局开关。
async fn harness(auto_wake: bool) -> Harness {
    let root = std::env::temp_dir().join(format!("apiarist-wake-it-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).expect("创建临时目录");
    let (base_url, seen) = spawn_provider().await;
    let store = Arc::new(Store::open(&root.join("state.db")).expect("打开状态库"));
    store.ensure_default_project().expect("默认项目");
    let models = Arc::new(ModelManager::new(store.clone()));
    models
        .upsert(
            "ep-wake",
            "唤醒端点",
            &base_url,
            None,
            &["m1".to_string()],
            true,
        )
        .expect("登记假端点");
    let session = store
        .create_session(
            "唤醒收件人",
            Some("ep-wake"),
            Some("m1"),
            root.join("workdir").to_str(),
            None,
            "main",
        )
        .expect("创建会话");
    if auto_wake {
        apiarist_core::settings::update(&store, &json!({"orch.autoWake": true}), "test", "client")
            .expect("打开 autoWake");
    }
    let app = build_app(store.clone());
    Harness {
        store,
        app,
        seen,
        session_id: session.id,
        root,
    }
}

/// 建编排（收件人 = 会话）+ 单任务 verified + 收敛落凭据，返回 scope_id。
fn converged_scope(h: &Harness) -> String {
    let sid = h
        .store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "唤醒链编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 1,
            concurrency: 1,
            budget: &json!({}),
            source: "session",
            notify_session: Some(&h.session_id),
        })
        .expect("建编排")
        .id;
    let task = h
        .store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "子任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .expect("建任务");
    h.store
        .finish_task(&task.id, "verified", None)
        .expect("任务终态");
    h.store
        .converge_scope(&sid, "done", Some(&h.session_id))
        .expect("收敛落凭据");
    sid
}

/// 主验收链：收敛凭据 → relay 投递 → 会话真的起一轮，且模型在请求体里读到终态明细。
#[tokio::test]
async fn converged_scope_wakes_session_and_round_reads_details() {
    let h = harness(true).await;
    converged_scope(&h);

    assert_eq!(deliver_pending(&h.app).await, 1, "应投递 1 行");

    // 会话真的起了一轮：带前缀的用户消息落库 + 模型回复落库。
    let msgs = h.store.list_messages(&h.session_id, None).unwrap();
    assert!(
        msgs.iter()
            .any(|m| m.role == "user" && m.content.starts_with("[编排自动唤醒]")),
        "唤醒消息应带可见前缀，实际：{:?}",
        msgs.iter()
            .map(|m| (&m.role, &m.content))
            .collect::<Vec<_>>()
    );
    assert!(
        msgs.iter()
            .any(|m| m.role == "assistant" && m.content.contains("收到")),
        "模型应完成回复"
    );

    // 模型读到终态明细：发出去的请求体里有编排名与状态明细。
    let seen = h.seen.lock_recover();
    let dump = seen.last().expect("应有模型请求").to_string();
    assert!(
        dump.contains("唤醒链编排") && dump.contains("已验证"),
        "明细缺失：{dump}"
    );
    drop(seen);

    // 凭据标记投递 + 控制日志留下 scope.wake 事件。
    assert!(h.store.pending_wake(8).unwrap().is_empty());
    let events = h.store.task_events_between(0, i64::MAX).unwrap();
    assert!(
        events.iter().any(|e| e.kind == "scope.wake"),
        "控制日志应有 scope.wake 事件"
    );
    std::fs::remove_dir_all(&h.root).ok();
}

/// single-flight：收件人已有轮次在跑 → 合并不起第二轮；轮次结束后补投成功。
#[tokio::test]
async fn busy_session_merges_then_redelivers() {
    let h = harness(true).await;
    converged_scope(&h);

    // 模拟「已有轮次在跑」：登记取消句柄且接收端存活（run_active 判忙的依据）。
    let (tx, rx) = tokio::sync::watch::channel(false);
    h.app
        .runs
        .lock_recover()
        .insert(h.session_id.clone(), RunHandle { cancel: tx });

    assert_eq!(deliver_pending(&h.app).await, 0, "忙时不得起第二轮");
    assert_eq!(
        h.store.pending_wake(8).unwrap().len(),
        1,
        "合并：行保持未投递"
    );
    assert!(h
        .store
        .list_messages(&h.session_id, None)
        .unwrap()
        .is_empty());

    // 轮次结束（接收端 drop）→ 下轮 relay 补投。
    drop(rx);
    assert_eq!(deliver_pending(&h.app).await, 1, "空闲后应补投");
    assert!(h.store.pending_wake(8).unwrap().is_empty());
    std::fs::remove_dir_all(&h.root).ok();
}

/// 开关默认关：只落 outbox 不投递、会话零消息；打开后续投（证明是开关行为而非数据丢失）。
#[tokio::test]
async fn switch_off_only_parks_outbox_row() {
    let h = harness(false).await;
    converged_scope(&h);

    assert_eq!(deliver_pending(&h.app).await, 0, "开关关闭不得投递");
    assert_eq!(h.store.pending_wake(8).unwrap().len(), 1);
    assert!(h
        .store
        .list_messages(&h.session_id, None)
        .unwrap()
        .is_empty());

    apiarist_core::settings::update(&h.store, &json!({"orch.autoWake": true}), "test", "client")
        .unwrap();
    assert_eq!(deliver_pending(&h.app).await, 1, "打开开关后应续投");
    std::fs::remove_dir_all(&h.root).ok();
}

/// 重启续投：新 Store 连接 + 新 App（内存态清零），库里未投递的行仍能被投出去。
#[tokio::test]
async fn undelivered_row_survives_restart() {
    let h = harness(true).await;
    converged_scope(&h);
    let db = h.root.join("state.db");
    // 「进程重启」：丢掉旧 App 与旧 Store，只留库文件。
    drop(h.app);
    drop(h.store);

    let store2 = Arc::new(Store::open(&db).expect("重启后打开状态库"));
    let app2 = build_app(store2.clone());
    assert_eq!(deliver_pending(&app2).await, 1, "重启后未投递行应续投");
    assert!(store2.pending_wake(8).unwrap().is_empty());
    std::fs::remove_dir_all(&h.root).ok();
}
