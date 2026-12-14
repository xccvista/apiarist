//! 端点 WS 协议集成测试（review M6）：
//! 走**真实**的 axum 路由 + WebSocket 帧，覆盖握手与错误路径——
//! 这些路径在单测里被 `dispatch` 的纯函数边界挡住，只有端到端才能验证
//! 「帧进 → 帧出 → 连接处置」的完整语义。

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

/// 起一个最小内核：临时库 + 随机端口，返回 (ws 地址, token)。
/// 测试进程退出后临时目录残留可接受（系统 tmp 语义）。
async fn spawn_test_kernel() -> (String, String) {
    let root = std::env::temp_dir().join(format!("apiarist-ws-it-{}", uuid::Uuid::new_v4()));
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
    let router = Router::new().route("/ws", any(ws_handler)).with_state(app);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("绑定端口");
    let addr = listener.local_addr().expect("读取端口");
    tokio::spawn(async move {
        axum::serve(listener, router).await.ok();
    });
    (format!("ws://{addr}/ws"), "test-token".into())
}

/// 建立连接并读一帧文本，解析为 JSON。
async fn connect(
    ws: &str,
) -> tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>> {
    let (socket, _) = tokio_tungstenite::connect_async(ws)
        .await
        .expect("建立 WS 连接");
    socket
}

async fn send_text(
    socket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    text: &str,
) {
    socket
        .send(Message::Text(text.into()))
        .await
        .expect("发送帧");
}

/// 读一帧文本并解析 JSON（带超时，避免断连场景挂死）。
async fn recv_json(
    socket: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
) -> Value {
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
async fn handshake_ok_returns_protocol_version() {
    let (ws, token) = spawn_test_kernel().await;
    let mut socket = connect(&ws).await;
    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"token":token}}).to_string(),
    )
    .await;
    let reply = recv_json(&mut socket).await;
    assert_eq!(reply["id"], json!(1));
    assert_eq!(reply["result"]["protocolVersion"], json!(1));
    assert!(reply.get("error").is_none(), "握手不应报错: {reply}");
}

#[tokio::test]
async fn handshake_rejects_bad_token() {
    let (ws, _token) = spawn_test_kernel().await;
    let mut socket = connect(&ws).await;
    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"token":"wrong"}})
            .to_string(),
    )
    .await;
    // 服务端对坏 token「回错误帧后立即断线」；断线与帧的送达顺序不保证，
    // 客户端可观察到的拒绝信号 = 错误帧 或 连接终止，二者必居其一。
    let first = tokio::time::timeout(std::time::Duration::from_secs(5), socket.next())
        .await
        .expect("等待响应超时");
    match first {
        Some(Ok(Message::Text(t))) => {
            let reply: Value = serde_json::from_str(&t.to_string()).expect("错误帧应为 JSON");
            assert!(
                reply["error"].is_object(),
                "坏 token 必须返回 error: {reply}"
            );
        }
        None | Some(Err(_)) | Some(Ok(Message::Close(_))) => {}
        other => panic!("坏 token 后期待错误帧或断线，实际 {other:?}"),
    }
}

#[tokio::test]
async fn method_before_initialize_is_rejected_and_closed() {
    let (ws, _token) = spawn_test_kernel().await;
    let mut socket = connect(&ws).await;
    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":7,"method":"session/list","params":{}}).to_string(),
    )
    .await;
    // 与坏 token 同理：服务端发错误帧后立即 break，帧与断线的相对顺序不保证。
    let first = tokio::time::timeout(std::time::Duration::from_secs(5), socket.next())
        .await
        .expect("等待响应超时");
    match first {
        Some(Ok(Message::Text(t))) => {
            let reply: Value = serde_json::from_str(&t.to_string()).expect("错误帧应为 JSON");
            assert!(
                reply["error"]["message"]
                    .as_str()
                    .unwrap_or_else(|| panic!("期待错误帧: {reply}"))
                    .contains("initialize"),
                "未握手的调用应被拒绝: {reply}"
            );
        }
        None | Some(Err(_)) | Some(Ok(Message::Close(_))) => {}
        other => panic!("未握手时期待错误帧或断线，实际 {other:?}"),
    }
}

#[tokio::test]
async fn invalid_json_frame_gets_error_and_stays_open() {
    let (ws, token) = spawn_test_kernel().await;
    let mut socket = connect(&ws).await;
    // 先握手，确保错误后的“继续可用”不是错觉。
    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"token":token}}).to_string(),
    )
    .await;
    recv_json(&mut socket).await;

    send_text(&mut socket, "{ 这不是 JSON").await;
    let reply = recv_json(&mut socket).await;
    assert!(reply["error"].is_object(), "非法 JSON 应回 error: {reply}");
    assert_eq!(reply["id"], Value::Null);

    // 连接仍可用：再来一次正常调用。
    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":2,"method":"session/list","params":{}}).to_string(),
    )
    .await;
    let ok = recv_json(&mut socket).await;
    assert_eq!(ok["id"], json!(2));
    assert!(ok["error"].is_null(), "非法帧后连接应继续使用: {ok}");
}

#[tokio::test]
async fn unknown_method_returns_error_frame() {
    let (ws, token) = spawn_test_kernel().await;
    let mut socket = connect(&ws).await;
    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"token":token}}).to_string(),
    )
    .await;
    recv_json(&mut socket).await;

    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":9,"method":"no/such","params":{}}).to_string(),
    )
    .await;
    let reply = recv_json(&mut socket).await;
    assert_eq!(reply["id"], json!(9));
    assert!(reply["error"]["message"]
        .as_str()
        .unwrap_or_else(|| panic!("未知方法应回 error: {reply}"))
        .contains("未知方法"));
}

#[tokio::test]
async fn session_new_over_ws_roundtrips() {
    // 正常路径端到端：验证集成测试骨架本身工作，不只是错误分支。
    let (ws, token) = spawn_test_kernel().await;
    let mut socket = connect(&ws).await;
    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"token":token}}).to_string(),
    )
    .await;
    recv_json(&mut socket).await;

    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":2,"method":"session/new","params":{}}).to_string(),
    )
    .await;
    let reply = recv_json(&mut socket).await;
    assert_eq!(reply["id"], json!(2));
    assert!(
        reply["result"]["sessionId"].is_string(),
        "session/new 应返回 sessionId: {reply}"
    );
}

#[tokio::test]
async fn orch_roles_set_get_roundtrips_over_ws() {
    let (ws, token) = spawn_test_kernel().await;
    let mut socket = connect(&ws).await;
    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"token":token}}).to_string(),
    )
    .await;
    recv_json(&mut socket).await;
    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":2,"method":"orchestration/roles/get","params":{}}).to_string(),
    )
    .await;
    let reply = recv_json(&mut socket).await;
    assert_eq!(reply["result"]["version"], json!(1));
    assert_eq!(
        reply["result"]["roles"].as_array().map(|a| a.len()),
        Some(4)
    );
    send_text(&mut socket, &json!({"jsonrpc":"2.0","id":3,"method":"orchestration/roles/set","params":{"bindings":{"version":1,"roles":[{"role":"vision","name_zh":"视觉","model":"qwen-vl","prompt":"看图","source":"imported"}]}}}).to_string()).await;
    let reply = recv_json(&mut socket).await;
    assert!(reply["error"].is_null(), "roles/set 不应报错: {reply}");
    send_text(
        &mut socket,
        &json!({"jsonrpc":"2.0","id":4,"method":"orchestration/roles/get","params":{}}).to_string(),
    )
    .await;
    let reply = recv_json(&mut socket).await;
    assert_eq!(
        reply["result"]["roles"].as_array().map(|a| a.len()),
        Some(1)
    );
    assert_eq!(reply["result"]["roles"][0]["role"], json!("vision"));
    assert_eq!(reply["result"]["roles"][0]["source"], json!("imported"));
    send_text(&mut socket, &json!({"jsonrpc":"2.0","id":5,"method":"orchestration/roles/set","params":{"bindings":{"version":2,"roles":[]}}}).to_string()).await;
    let reply = recv_json(&mut socket).await;
    assert!(
        reply["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("version"),
        "version 校验应报错: {reply}"
    );
}
