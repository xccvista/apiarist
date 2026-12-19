//! 请求 / 响应式客户端（CLI 用）。

use anyhow::{anyhow, Result};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio_tungstenite::tungstenite::Message;

use super::endpoint::endpoint_info;

/// 连接层（传输）失败：连接、发送、读取、对端关闭。
///
/// 与内核回的 JSON-RPC 业务 error 帧分开成独立类型，调用方按类型归类可重试性，
/// 不需要靠比对错误文案的子串猜测（文案一改分类就漂移）。
#[derive(Debug)]
pub struct TransportError(pub String);

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TransportError {}

fn transport(message: String) -> anyhow::Error {
    anyhow::Error::new(TransportError(message))
}

/// 极简 JSON-RPC 客户端：连接内核、握手、发请求、等响应。
///
/// 期间收到的**通知**（如 `session/prompt` 的流式增量）通过 `on_notify` 回调抛出。
pub struct Client {
    ws: tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    next_id: u64,
}

impl Client {
    /// 连接本机内核并完成握手。
    ///
    /// # Errors
    ///
    /// - 端点信息不可用（内核未运行 / 端点文件缺失）；
    /// - WebSocket 握手失败；
    /// - `initialize` 握手被内核拒绝（如 token 失效）。
    pub async fn connect() -> Result<Self> {
        let info = endpoint_info().map_err(|e| transport(e.to_string()))?;
        Self::connect_endpoint(info.port, &info.token).await
    }

    /// 连接指定地址与握手令牌的本机内核（测试 / 嵌入方显式传入端点）。
    ///
    /// # Errors
    ///
    /// 同 [`Client::connect`]。
    pub async fn connect_endpoint(port: u16, token: &str) -> Result<Self> {
        let url = format!("ws://127.0.0.1:{port}/ws");
        let (ws, _) = tokio_tungstenite::connect_async(url)
            .await
            .map_err(|e| transport(format!("连接内核失败: {e}")))?;
        let mut client = Client { ws, next_id: 0 };
        client
            .call("initialize", json!({ "token": token }), |_| {})
            .await?;
        Ok(client)
    }

    /// 发起一次请求并等待响应；期间的通知交给 `on_notify`。
    ///
    /// # Errors
    ///
    /// - 底层发送 / 接收失败（连接已断）；
    /// - 内核返回 JSON-RPC error 帧（错误文案透传自内核）。
    pub async fn call<F: FnMut(&Value)>(
        &mut self,
        method: &str,
        params: Value,
        mut on_notify: F,
    ) -> Result<Value> {
        self.call_with(method, params, move |v| {
            on_notify(v);
            None
        })
        .await
    }

    /// 与 [`Client::call`] 相同，但通知回调可以返回 `(method, params)`，
    /// 表示**在同一条连接上立即回发一条请求**——用于 CLI 在等待 `session/prompt`
    /// 响应期间回复内核推来的 `permission/request`（授权裁定不能等本轮结束）。
    ///
    /// 回发请求使用独立的 id，其响应帧不会与原始请求混淆，会被忽略。
    ///
    /// # Errors
    ///
    /// - 同 [`Client::call`]；回发通知请求的响应帧被忽略，不影响本方法结果。
    pub async fn call_with<F>(
        &mut self,
        method: &str,
        params: Value,
        mut on_notify: F,
    ) -> Result<Value>
    where
        F: FnMut(&Value) -> Option<(String, Value)>,
    {
        self.next_id += 1;
        let id = self.next_id;
        let req = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        self.ws
            .send(Message::Text(req.to_string()))
            .await
            .map_err(|e| transport(format!("发送失败: {e}")))?;

        loop {
            let Some(msg) = self.ws.next().await else {
                return Err(transport("连接已关闭".to_string()));
            };
            let text = match msg.map_err(|e| transport(format!("读取失败: {e}")))? {
                Message::Text(t) => t,
                Message::Close(_) => return Err(transport("内核关闭了连接".to_string())),
                _ => continue,
            };
            let v: Value = serde_json::from_str(&text)?;
            // 通知（无 id）
            if v.get("id").is_none() && v.get("method").is_some() {
                if let Some((m, p)) = on_notify(&v) {
                    self.next_id += 1;
                    let frame = json!({
                        "jsonrpc": "2.0",
                        "id": self.next_id,
                        "method": m,
                        "params": p,
                    });
                    self.ws
                        .send(Message::Text(frame.to_string()))
                        .await
                        .map_err(|e| transport(format!("发送回执失败: {e}")))?;
                }
                continue;
            }
            if v.get("id").and_then(|i| i.as_u64()) == Some(id) {
                if let Some(err) = v.get("error") {
                    let msg = err
                        .get("message")
                        .and_then(|m| m.as_str())
                        .unwrap_or("未知错误");
                    return Err(anyhow!("{msg}"));
                }
                return Ok(v.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }
}
