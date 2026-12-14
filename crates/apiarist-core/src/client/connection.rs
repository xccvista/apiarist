//! WebSocket 连接层：类型别名、重连退避、握手与单连接命令/通知循环。

use anyhow::Result;
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use tokio::sync::{mpsc, oneshot};
use tokio_tungstenite::tungstenite::Message;

use super::endpoint::{endpoint_info, ws_url};
use super::event::{ClientCommand, KernelEvent};

/// 内核 WebSocket 的具体类型（loopback，无 TLS 但实际连接可能是 MaybeTlsStream）。
pub(super) type KernelWs =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;
pub(super) type KernelSink = SplitSink<KernelWs, Message>;
pub(super) type KernelStream = SplitStream<KernelWs>;

/// 自动重连退避：300ms 起，指数退避到 5s 封顶（P2-6）。
pub(super) fn reconnect_delay(attempt: u32) -> std::time::Duration {
    let shift = attempt.min(5);
    let millis = 300u64.saturating_mul(2u64.saturating_pow(shift)).min(5_000);
    std::time::Duration::from_millis(millis)
}

/// 读一次端点信息、连上并完成握手。
///
/// 每次重连都重新读 `endpoint.json`：内核重启后端口与 token 都可能变化，
/// 缓存首次连接的信息会在重连时拿到错误 token 或连到旧端口。
pub(super) async fn connect_and_handshake(
    next_id: &mut u64,
) -> Result<(KernelSink, KernelStream), String> {
    let info = endpoint_info().map_err(|e| e.to_string())?;
    let (ws, _) = tokio_tungstenite::connect_async(ws_url(&info))
        .await
        .map_err(|e| format!("连接内核失败: {e}"))?;
    let (mut sink, mut stream) = ws.split();
    *next_id = next_id.saturating_add(1);
    let handshake = json!({
        "jsonrpc": "2.0", "id": *next_id, "method": "initialize",
        "params": { "token": info.token }
    });
    sink.send(Message::Text(handshake.to_string()))
        .await
        .map_err(|_| "发送握手帧失败".to_string())?;
    loop {
        let msg = stream
            .next()
            .await
            .ok_or_else(|| "内核在握手期间关闭了连接".to_string())?;
        let text = match msg {
            Ok(Message::Text(t)) => t,
            Ok(Message::Close(_)) => return Err("内核关闭了连接".to_string()),
            Ok(_) => continue,
            Err(e) => return Err(format!("握手读取失败: {e}")),
        };
        let Ok(v) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        if v.get("id").and_then(|i| i.as_u64()) != Some(*next_id) {
            continue;
        }
        if let Some(err) = v.get("error") {
            let msg = err
                .get("message")
                .and_then(|m| m.as_str())
                .unwrap_or("未知错误");
            return Err(format!("握手被拒绝: {msg}"));
        }
        return Ok((sink, stream));
    }
}

/// 单条连接的命令 / 通知循环；返回断线原因供上层显示与重连。
pub(super) async fn serve_connection(
    mut sink: KernelSink,
    mut stream: KernelStream,
    cmd_rx: &mut mpsc::UnboundedReceiver<ClientCommand>,
    ev_tx: &mpsc::UnboundedSender<KernelEvent>,
    next_id: &mut u64,
) -> String {
    let mut pending: HashMap<u64, oneshot::Sender<Result<Value, String>>> = HashMap::new();
    let reason = loop {
        tokio::select! {
            cmd = cmd_rx.recv() => {
                let Some(ClientCommand::Call { method, params, reply }) = cmd else {
                    break "客户端命令通道已关闭".to_string();
                };
                *next_id = next_id.saturating_add(1);
                let id = *next_id;
                let req = json!({
                    "jsonrpc": "2.0", "id": id, "method": method, "params": params
                });
                if sink.send(Message::Text(req.to_string())).await.is_err() {
                    if reply.send(Err("连接已关闭".into())).is_err() {
                        // 调用方已放弃等待；无需额外处理。
                    }
                    break "连接已关闭".to_string();
                }
                pending.insert(id, reply);
            }
            msg = stream.next() => {
                let text = match msg {
                    None => break "内核关闭了连接".to_string(),
                    Some(Ok(Message::Text(t))) => t,
                    Some(Ok(Message::Close(_))) => break "内核关闭了连接".to_string(),
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => break format!("读取失败: {e}"),
                };
                let Ok(v) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                if v.get("id").is_none() {
                    if let Some(m) = v.get("method").and_then(|m| m.as_str()) {
                        let params = v.get("params").cloned().unwrap_or(json!({}));
                        if ev_tx
                            .send(KernelEvent::Notification {
                                method: m.to_string(),
                                params,
                            })
                            .is_err()
                        {
                            break "视图事件通道已关闭".to_string();
                        }
                    }
                    continue;
                }
                if let Some(id) = v.get("id").and_then(|i| i.as_u64()) {
                    if let Some(reply) = pending.remove(&id) {
                        let result = if let Some(err) = v.get("error") {
                            Err(err
                                .get("message")
                                .and_then(|m| m.as_str())
                                .unwrap_or("未知错误")
                                .to_string())
                        } else {
                            Ok(v.get("result").cloned().unwrap_or(Value::Null))
                        };
                        if reply.send(result).is_err() {
                            // 调用方可能已超时；连接本身仍然可用，继续处理后续帧。
                        }
                    }
                }
            }
        }
    };
    for (_, reply) in pending.drain() {
        if reply.send(Err(reason.clone())).is_err() {
            // 调用方已离开，忽略。
        }
    }
    reason
}
