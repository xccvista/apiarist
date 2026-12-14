//! 权限通知的端到端测试（#139）：一次裁定必须让**所有**已连窗口收到
//! `permission/resolved`。这里走真实 axum 路由 + WebSocket，覆盖广播总线到 WS
//! 转发这一段——单测只能证明 `Broker` 发了，证不了连接会把它送出去。

use std::sync::Arc;

use axum::routing::any;
use axum::Router;
use apiarist_core::endpoint::{ws_handler, App, AppConfig};
use apiarist_core::mcp::McpRegistry;
use apiarist_core::models::ModelManager;
use apiarist_core::orchestrator::Orchestrator;
use apiarist_core::permission::Broker;
use apiarist_core::state::Store;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// 起一个最小内核，额外把 [`App`] 交给测试：广播测试需要直接驱动 `Broker::ask`，
/// 不依赖在线模型。
async fn spawn_kernel() -> (String, String, Arc<App>) {
    let root = std::env::temp_dir().join(format!("apiarist-ws-notify-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).expect("创建临时目录");
    let store = Arc::new(Store::open(&root.join("state.db")).expect("打开状态库"));
    let models = Arc::new(ModelManager::new(store.clone()));
    let broker = Arc::new(Broker::with_store(store.clone()));
    let mcp = Arc::new(McpRegistry::new(Vec::new(), broker.clone()));
    let (shutdown_tx, _shutdown_rx) = tokio::sync::watch::channel(false);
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
        runs: std::sync::Mutex::new(std::collections::HashMap::new()),
        broker: broker.clone(),
        mcp: mcp.clone(),
        shutdown: shutdown_tx,
        runtime,
        orch,
    });
    let router = Router::new()
        .route("/ws", any(ws_handler))
        .with_state(app.clone());
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("绑定端口");
    let addr = listener.local_addr().expect("读取端口");
    tokio::spawn(async move {
        axum::serve(listener, router).await.ok();
    });
    (format!("ws://{addr}/ws"), "test-token".into(), app)
}

async fn connect(ws: &str) -> Socket {
    let (socket, _) = tokio_tungstenite::connect_async(ws)
        .await
        .expect("建立 WS 连接");
    socket
}

async fn send_text(socket: &mut Socket, text: &str) {
    socket
        .send(Message::Text(text.into()))
        .await
        .expect("发送帧");
}

/// 握手（`initialize`），返回该连接的 initialize 响应。
async fn handshake(socket: &mut Socket, token: &str) -> Value {
    send_text(
        socket,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"token":token}}).to_string(),
    )
    .await;
    let reply = recv_json(socket).await;
    assert!(reply.get("error").is_none(), "握手不应报错: {reply}");
    reply
}

/// 读一帧文本并解析 JSON（带超时，避免断连场景挂死）。
async fn recv_json(socket: &mut Socket) -> Value {
    let frame = tokio::time::timeout(std::time::Duration::from_secs(5), socket.next())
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

#[tokio::test]
async fn reply_to_unknown_request_returns_error_frame() {
    let (ws, token, _app) = spawn_kernel().await;
    let mut socket = connect(&ws).await;
    handshake(&mut socket, &token).await;
    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":2,"method":"permission/reply",
                "params":{"requestId":"nope","decision":"allow_once"}})
        .to_string(),
    )
    .await;
    let reply = recv_json(&mut socket).await;
    assert_eq!(reply["id"], json!(2), "应答必须带回请求 id");
    assert!(
        reply.get("error").is_some(),
        "未知 requestId 必须报错，实际：{reply}"
    );
}

use apiarist_core::permission::{AskResult, Decision, Need, PermissionRequest};

/// #139：A 窗口点了允许，B 窗口的授权卡不能继续停在等待确认。
#[tokio::test]
async fn resolved_notification_reaches_every_connected_window() {
    let (ws, token, app) = spawn_kernel().await;
    let mut a = connect(&ws).await;
    handshake(&mut a, &token).await;
    let mut b = connect(&ws).await;
    handshake(&mut b, &token).await;

    let (out_tx, _out_rx) = tokio::sync::mpsc::channel::<String>(8);
    let (_cancel_tx, cancel_rx) = tokio::sync::watch::channel(false);
    let broker = app.broker.clone();
    let rid = "req-broadcast".to_string();
    let asked = tokio::spawn(async move {
        let mut cancel_rx = cancel_rx;
        broker
            .ask(
                PermissionRequest {
                    id: rid,
                    session_id: "s-notify".into(),
                    kind: "exec",
                    summary: "执行命令".into(),
                    detail: "cargo test".into(),
                    scope: "exec".into(),
                },
                &Need::Exec,
                &out_tx,
                &mut cancel_rx,
            )
            .await
    });

    let mut found = false;
    for req_id in 10i64..60 {
        send_text(
            &mut a,
            &json!({
                "jsonrpc": "2.0",
                "id": req_id,
                "method": "permission/requests",
                "params": {"state": "pending"}
            })
            .to_string(),
        )
        .await;
        let v = recv_json(&mut a).await;
        if v["result"]["requests"].as_array().is_some_and(|arr| {
            arr.iter()
                .any(|item| item["requestId"] == json!("req-broadcast"))
        }) {
            found = true;
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    assert!(found, "内核应先登记该待审批项");

    send_text(
        &mut a,
        &json!({
            "jsonrpc": "2.0",
            "id": 99,
            "method": "permission/reply",
            "params": {"requestId": "req-broadcast", "decision": "allow_once"}
        })
        .to_string(),
    )
    .await;

    let mut ack = serde_json::Value::Null;
    for _ in 0..4 {
        let v = recv_json(&mut a).await;
        if v["id"] == json!(99) {
            ack = v;
            break;
        }
    }
    assert_eq!(ack["id"], json!(99), "A 连接应拿到 reply 的应答帧");
    assert!(ack.get("error").is_none(), "裁定不应报错：{ack}");

    let mut note = serde_json::Value::Null;
    for _ in 0..4 {
        let v = recv_json(&mut b).await;
        if v["method"] == json!("permission/resolved") {
            note = v;
            break;
        }
    }
    assert_eq!(
        note["method"],
        json!("permission/resolved"),
        "B 连接应收到 resolved 通知：{note}"
    );
    assert_eq!(
        note["params"]["requestId"],
        json!("req-broadcast"),
        "resolved 通知应带 requestId：{note}"
    );
    assert_eq!(
        note["params"]["reason"],
        json!("resolved"),
        "resolved 通知 reason 应为 resolved：{note}"
    );

    // 裁定必须原样送回询问方（`ask` 是这条轮次的唯一出口），本轮也没有取消。
    let outcome = asked.await;
    assert!(
        matches!(outcome, Ok(AskResult::Decision(Decision::AllowOnce))),
        "裁定应原样送达询问方，且本轮不应被取消"
    );
}
