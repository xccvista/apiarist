//! 假 OpenAI 兼容 Provider：捕获真实请求体并按 SSE 返回。

use axum::body::Body;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::post;
use axum::{Json, Router};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};
use tokio::net::TcpListener;

pub struct MockProvider {
    pub port: u16,
    pub requests: Arc<Mutex<Vec<Value>>>,
}

impl MockProvider {
    pub fn requests(&self) -> Vec<Value> {
        self.requests.lock().expect("锁未毒化").clone()
    }

    pub fn request_texts(&self) -> Vec<String> {
        self.requests()
            .iter()
            .map(|r| serde_json::to_string(&r["messages"]).unwrap_or_default())
            .collect()
    }
}

#[derive(Clone)]
struct MockState {
    requests: Arc<Mutex<Vec<Value>>>,
    reply: Arc<Mutex<String>>,
}

async fn chat_handler(State(state): State<MockState>, Json(body): Json<Value>) -> Response {
    state.requests.lock().expect("锁未毒化").push(body.clone());
    let is_verify = body["messages"]
        .as_array()
        .map(|msgs| {
            msgs.iter().any(|m| {
                m["role"] == "system"
                    && m["content"]
                        .as_str()
                        .is_some_and(|c| c.contains("语义核对器"))
            })
        })
        .unwrap_or(false);
    let text = if is_verify {
        r#"{"verdict":"pass","reason":"mock 核对通过"}"#.to_string()
    } else {
        state.reply.lock().expect("锁未毒化").clone()
    };
    let frame =
        json!({"choices":[{"delta":{"role":"assistant","content":text},"finish_reason":"stop"}]});
    let body = format!("data: {frame}\n\ndata: [DONE]\n\n");
    Response::builder()
        .status(StatusCode::OK)
        .header("content-type", "text/event-stream")
        .body(Body::from(body))
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

pub async fn spawn_mock_provider() -> MockProvider {
    spawn_mock_provider_with_output("mock-local 已完成分析：接口一致，详见结论。").await
}

/// 可自定义普通任务回复内容的假 Provider（语义核对器回复保持固定 pass）。
pub async fn spawn_mock_provider_with_output(reply: &str) -> MockProvider {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let state = MockState {
        requests: requests.clone(),
        reply: Arc::new(Mutex::new(reply.to_string())),
    };
    let router = Router::new()
        .route("/v1/chat/completions", post(chat_handler))
        .with_state(state);
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定 mock 端口");
    let port = listener.local_addr().expect("读取 mock 端口").port();
    tokio::spawn(async move {
        axum::serve(listener, router).await.ok();
    });
    MockProvider { port, requests }
}
