//! WebSocket 接入与消息循环。

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::Response;
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::mpsc;

use super::*;

pub async fn ws_handler(ws: WebSocketUpgrade, State(app): State<Arc<App>>) -> Response {
    ws.on_upgrade(move |socket| handle_socket(socket, app))
}

pub(crate) async fn handle_socket(mut socket: WebSocket, app: Arc<App>) {
    let (out_tx, mut out_rx) = mpsc::channel::<String>(256);
    let mut authed = false;
    // 停机时主动断开长连接：否则 hyper 的 graceful shutdown 会一直等 WS 挂着的连接，
    // 内核退不出去，只能被父进程强杀。
    let mut shutting = app.shutdown.subscribe();
    // 编排 outbox → 客户端通知（与请求响应共用同一条通道）。
    let mut orch_rx = app.orch.subscribe();
    // 权限终态广播 → 所有已连窗口清卡片（A 端裁定后 B 端不能留僵尸卡）。
    let mut perm_rx = app.broker.subscribe();

    loop {
        tokio::select! {
            _ = shutting.changed() => break,
            ev = orch_rx.recv() => {
                match ev {
                    Ok(frame) => {
                        if authed && socket.send(Message::Text(frame.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
            ev = perm_rx.recv() => {
                match ev {
                    Ok(frame) => {
                        if authed && socket.send(Message::Text(frame.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                    Err(_) => break,
                }
            }
            incoming = socket.recv() => {
                let Some(Ok(msg)) = incoming else { break };
                let text = match msg {
                    Message::Text(t) => t.to_string(),
                    Message::Binary(b) => String::from_utf8_lossy(&b).to_string(),
                    Message::Close(_) => break,
                    _ => continue,
                };
                let Ok(v) = serde_json::from_str::<Value>(&text) else {
                    let _ = out_tx.send(error_frame(Value::Null, "帧不是合法 JSON")).await;
                    continue;
                };
                let id = v.get("id").cloned().unwrap_or(Value::Null);
                let method = v.get("method").and_then(|m| m.as_str()).unwrap_or("").to_string();
                let params = v.get("params").cloned().unwrap_or(json!({}));

                if !authed {
                    if method != "initialize" {
                        let _ = out_tx.send(error_frame(id, "握手失败：先调用 initialize")).await;
                        break;
                    }
                    let supplied = params.get("token").and_then(|t| t.as_str()).unwrap_or("");
                    if supplied != app.token {
                        let _ = out_tx.send(error_frame(id, "握手失败：token 无效")).await;
                        break;
                    }
                    authed = true;
                    let _ = out_tx
                        .send(result_frame(id, json!({ "protocolVersion": 1, "agentCapabilities": {} })))
                        .await;
                    continue;
                }

                if method == "session/prompt" || method == "session/new" {
                    // 长任务：单独 spawn，避免阻塞收帧（session/new 结果立回，
                    // 随后的在线模型校验在后台跑，完成时推 `session/checks` 通知）
                    let app = app.clone();
                    let out_tx = out_tx.clone();
                    tokio::spawn(async move {
                        let outcome = if method == "session/prompt" {
                            run_prompt(&app, &params, &out_tx).await
                        } else {
                            new_session(&app, &params, &out_tx).await
                        };
                        match outcome {
                            Ok(result) => {
                                // 会话 / 消息已变更：写一条可重放事件供视图断线后增量恢复。
                                emit_domain_change(&app, &method, &params);
                                let _ = out_tx.send(result_frame(id, result)).await;
                            }
                            Err(e) => {
                                let _ = out_tx.send(error_frame(id, &e.to_string())).await;
                            }
                        }
                    });
                    continue;
                }

                let reply = dispatch(&app, &method, &params, id).await;
                // 只对成功响应发领域变更事件；失败调用不能让视图误判为需要刷新。
                if reply_is_success(&reply) {
                    emit_domain_change(&app, &method, &params);
                }
                let _ = out_tx.send(reply).await;
            }
            Some(out) = out_rx.recv() => {
                if socket.send(Message::Text(out.into())).await.is_err() {
                    break;
                }
            }
        }
    }
}
