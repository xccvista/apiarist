//! 观测基座：假 provider（记账每个请求体）+ 真内核 axum/WS + 一轮 `session/prompt`。
//!
//! 单测能证明「`compose_turn_system` 拼出来的字符串里没有词表」，但证不了**真发出去的
//! HTTP 请求体**长什么样——那才是模型实际看到的东西。所以这里不用 mock provider trait，
//! 而是起一个真的 loopback HTTP 服务，把每个 `/chat/completions` 请求体原样记账。

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{any, post};
use axum::Router;
use apiarist_core::endpoint::{ws_handler, App, AppConfig};
use apiarist_core::mcp::McpRegistry;
use apiarist_core::models::ModelManager;
use apiarist_core::orchestrator::Orchestrator;
use apiarist_core::permission::Broker;
use apiarist_core::state::{CapabilityInput, Store};
use apiarist_core::sync_ext::MutexExt;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// 判定假回复：固定给 `coding-task`，让落盘 / 投影 / 审计三条支路都能取值断言。
const VERDICT: &str = r#"{"intent":"coding-task","confidence":0.81,"reason":"要改代码"}"#;

/// 首轮输入：够长、不含 L0 短路词，必然触发一次旁路判定。
pub(crate) const FIRST_TEXT: &str = "请把登录页表单的校验补齐，然后确认改动范围";

/// 一次 SSE 响应体：正文 + finish_reason + `[DONE]`（缺终止标记会被判为上游掐断）。
fn sse(content: &str) -> String {
    let delta = json!({"choices": [{"index": 0, "delta": {"content": content}}]});
    let stop = json!({"choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]});
    format!("data: {delta}\n\ndata: {stop}\n\ndata: [DONE]\n\n")
}

/// 假 provider：把每个请求体记账，按「有没有 tools」分流回复。
///
/// 带 tools 的一定是主轮（`recognize_once` 显式 `tools: None`），所以这个分流本身
/// 也反向钉住了「判定请求不带工具」这条裁定。
async fn chat_completions(
    State(seen): State<Arc<Mutex<Vec<Value>>>>,
    body: String,
) -> impl IntoResponse {
    let req: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let bypass = req.get("tools").is_none();
    seen.lock_recover().push(req);
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/event-stream")],
        sse(if bypass { VERDICT } else { "收到" }),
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

/// 一轮下来的观测面：发给 provider 的请求体（按发出顺序）、会话工作目录、
/// 真机冒烟用：直接指向外部端点，没有请求体记账（构造点见 `intent_local_smoke.rs`）。
pub(crate) struct Endpoint {
    pub(crate) base_url: String,
    pub(crate) model: String,
    /// 只有假 provider 会记账发出去的请求体；真端点看不到报文，只能验落盘与投影。
    pub(crate) seen: Option<Arc<Mutex<Vec<Value>>>>,
}

/// 假 provider：回复由 harness 决定，能看到每个请求体——协议面的断言只能在这儿做。
pub(crate) async fn fake_endpoint() -> Endpoint {
    let (base_url, seen) = spawn_provider().await;
    Endpoint {
        base_url,
        model: "m1".into(),
        seen: Some(seen),
    }
}

/// 一轮下来的观测面：发给 provider 的请求体（按发出顺序，真端点为空）、会话 id、
/// 会话工作目录、落库消息的 (kind, 正文) 序列、整轮耗时。
pub(crate) struct Turn {
    pub(crate) bodies: Vec<Value>,
    pub(crate) session_id: String,
    pub(crate) working_dir: PathBuf,
    pub(crate) messages: Vec<(String, String)>,
    /// 整轮耗时只在真机冒烟里打印（假 provider 下这个数没有意义）。
    #[allow(dead_code)]
    pub(crate) elapsed_ms: u128,
    /// 会话状态库：审计支路的断言与冒烟的耗时打印都从这儿读。
    pub(crate) store: Arc<Store>,
}

/// 起真内核（axum + WS），发一轮 `session/prompt`，回抄观测面。
///
/// 每次调用都是全新的 temp 数据目录与 temp 工作目录，开/关两次之间除了能力位
/// 没有别的差异——`tools` 等值断言因此只可能在「旁路真的没参与判定」时成立。
pub(crate) async fn drive(ep: &Endpoint, enable_intent: bool, text: &str) -> Turn {
    let root = std::env::temp_dir().join(format!("apiarist-intent-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).expect("创建临时目录");
    let working_dir = root.join("workdir");
    let store = Arc::new(Store::open(&root.join("state.db")).expect("打开状态库"));
    if enable_intent {
        // 口径同 `intent::asset::register_intent`。「启动时会自动登记」由
        // `intent/tests/asset.rs` 钉住，这里只关心能力位开着时的运行时行为。
        let manifest = json!({"slug": "intent"});
        store
            .register_capability(CapabilityInput {
                kind: "plugin",
                id: "intent",
                name: "意图识别",
                version: Some("1.0.0"),
                description: None,
                scope: "builtin",
                project_id: None,
                path: None,
                manifest: &manifest,
                triggers: &[],
                source: "builtin",
            })
            .expect("登记意图能力");
        store
            .set_capability_enabled("plugin", "intent", true)
            .expect("启用意图能力");
    }

    let models = Arc::new(ModelManager::new(store.clone()));
    models
        .upsert(
            "ep-under-test",
            "被测端点",
            &ep.base_url,
            None,
            std::slice::from_ref(&ep.model),
            true,
        )
        .expect("登记被测端点");

    let broker = Arc::new(Broker::with_store(store.clone()));
    let (shutdown_tx, _shutdown_rx) = tokio::sync::watch::channel(false);
    let mcp = Arc::new(McpRegistry::new(Vec::new(), broker.clone()));
    // 端点级缓存等共用依赖收进 runtime；测试里不需要显式配置。
    // 先于 orch：worker 的执行依赖就是它。
    let runtime = apiarist_core::agent::AgentRuntime::new(
        store.clone(),
        models.clone(),
        broker.clone(),
        mcp.clone(),
        apiarist_core::agent::ProviderOverrides::default(),
    );
    let orch = Orchestrator::with_workers(store.clone(), runtime.clone());
    let app = Arc::new(App {
        store: store.clone(),
        models: models.clone(),
        config: AppConfig::default(),
        token: "test-token".into(),
        runs: Mutex::new(std::collections::HashMap::new()),
        broker: broker.clone(),
        mcp: mcp.clone(),
        shutdown: shutdown_tx,
        runtime,
        orch,
    });

    let router = Router::new()
        .route("/ws", any(ws_handler))
        .with_state(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定内核端口");
    let addr = listener.local_addr().expect("读取内核端口");
    tokio::spawn(async move {
        axum::serve(listener, router).await.ok();
    });

    let sess = store
        .create_session(
            "意图旁路",
            Some("ep-under-test"),
            Some(&ep.model),
            working_dir.to_str(),
            None,
            "main",
        )
        .expect("创建会话");

    let mut socket = tokio_tungstenite::connect_async(format!("ws://{addr}/ws"))
        .await
        .expect("建立 WS 连接")
        .0;
    socket
        .send(Message::Text(
            json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"token":"test-token"}})
                .to_string(),
        ))
        .await
        .expect("发送握手帧");
    let hello = recv_json(&mut socket).await;
    assert!(hello.get("error").is_none(), "握手不应报错：{hello}");

    let started = std::time::Instant::now();
    socket
        .send(Message::Text(
            json!({"jsonrpc":"2.0","id":2,"method":"session/prompt",
                   "params":{"sessionId":sess.id,"text":text}})
            .to_string(),
        ))
        .await
        .expect("发送 prompt 帧");
    // 期间会夹大量通知帧（旁路进度、正文 delta、工具事件），只等 id=2 的应答。
    // 真机冒烟里模型可能真去调工具，越界访问会推授权卡——测试端一律放行一次：
    // 不放行就要一直等到内核 300s 审批超时，冒烟跑不完（工作目录本身是 temp）。
    let mut reply = Value::Null;
    for _ in 0..4000 {
        let frame = recv_json(&mut socket).await;
        if frame["method"] == json!("permission/request") {
            if let Some(rid) = frame["params"]["requestId"].as_str() {
                socket
                    .send(Message::Text(
                        json!({"jsonrpc":"2.0","id":3,"method":"permission/reply",
                               "params":{"requestId":rid,"decision":"allow_once"}})
                        .to_string(),
                    ))
                    .await
                    .ok();
            }
            continue;
        }
        if frame["id"] == json!(2) {
            reply = frame;
            break;
        }
    }
    let elapsed_ms = started.elapsed().as_millis();
    assert!(
        reply.get("error").is_none(),
        "本轮不应失败：{}",
        reply["error"]
    );

    let bodies = ep
        .seen
        .as_ref()
        .map(|seen| seen.lock_recover().clone())
        .unwrap_or_default();
    let messages = store
        .list_messages(&sess.id, None)
        .expect("读会话消息")
        .into_iter()
        .map(|m| (m.kind, m.content))
        .collect();
    Turn {
        bodies,
        session_id: sess.id,
        working_dir,
        messages,
        elapsed_ms,
        store,
    }
}

/// 读一帧文本并解析 JSON（带超时，避免断连场景挂死）。
///
/// 超时 360s，**必须严格大于内核 `permission::ask::APPROVAL_TIMEOUT_SECS`（300s）**：
/// 客户端等得更短会把仍在等审批的轮次渲染成假终态（AGENTS.md §4）。真机冒烟打的是
/// 内网本地模型，单次调用实测可到 90s，也要求这个余量。
async fn recv_json(socket: &mut Socket) -> Value {
    let frame = tokio::time::timeout(std::time::Duration::from_secs(360), socket.next())
        .await
        .expect("等待帧超时")
        .expect("连接应仍打开")
        .expect("帧应可读");
    let text = match frame {
        Message::Text(t) => t.to_string(),
        other => panic!("期待文本帧，得到 {other:?}"),
    };
    serde_json::from_str(&text).expect("帧应为合法 JSON")
}
