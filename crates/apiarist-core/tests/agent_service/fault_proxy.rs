//! WS 故障代理：集成测试辅助模块。
//!
//! 在测试客户端与上游服务之间透明转发 WebSocket 帧，支持三种确定性故障：
//! 命中 method 时丢弃请求（可指定次数）、延迟请求（用于计时故障注入）、
//! 以及把请求转发给内核后丢弃对应响应（模拟结果已生效但回包丢失）。

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::Value;
use tokio::sync::{watch, Semaphore};
use tokio_tungstenite::tungstenite::Message;

#[derive(Default)]
struct FaultRules {
    drop_counts: HashMap<String, usize>,
    drop_response_counts: HashMap<String, usize>,
    delays: HashMap<String, Duration>,
}

/// 故障代理句柄：持有监听端口、故障规则槽位与关闭开关。
pub struct FaultProxy {
    /// 代理监听端口（绑定在 127.0.0.1）。
    pub port: u16,
    rules: Arc<Mutex<FaultRules>>,
    delay_started: Arc<Semaphore>,
    /// 关闭开关：发送 true 后 accept 循环退出。
    shutdown: watch::Sender<bool>,
}

impl FaultProxy {
    /// 登记下一个要丢弃的 method；命中该 method 的下一帧客户端请求将被丢弃。
    pub fn drop_next(&self, method: &str) {
        self.drop_next_n(method, 1);
    }

    /// 登记连续丢弃 `count` 次指定 method 请求；用于覆盖调用方随后的一次清理尝试。
    pub fn drop_next_n(&self, method: &str, count: usize) {
        if let Ok(mut rules) = self.rules.lock() {
            rules.drop_counts.insert(method.to_string(), count);
        }
    }

    /// 转发前把命中的请求延迟一段时间；测试可等待 [`Self::wait_delay_started`]。
    pub fn delay_next(&self, method: &str, delay: Duration) {
        if let Ok(mut rules) = self.rules.lock() {
            rules.delays.insert(method.to_string(), delay);
        }
    }

    /// 等待已登记的延迟请求真正到达代理（避免用固定 sleep 猜测时序）。
    pub async fn wait_delay_started(&self) {
        if let Ok(permit) = self.delay_started.acquire().await {
            permit.forget();
        }
    }

    /// 命中 method 的请求仍转发给内核，但丢弃内核对应响应并断开连接。
    pub fn drop_response_next(&self, method: &str) {
        if let Ok(mut rules) = self.rules.lock() {
            rules.drop_response_counts.insert(method.to_string(), 1);
        }
    }

    /// 关闭代理：accept 循环退出，不再接受新连接。
    pub fn shutdown(&self) {
        // 接收端已释放（accept 任务已退出）时发送失败，属对端消失，忽略
        let _ = self.shutdown.send(true);
    }
}

/// 启动故障代理并返回句柄；`upstream_port` 为上游服务的监听端口。
pub async fn spawn_fault_proxy(upstream_port: u16) -> FaultProxy {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("绑定故障代理端口");
    let port = listener.local_addr().expect("读取故障代理端口").port();
    let (shutdown_tx, mut shutdown_rx) = watch::channel(false);
    let rules = Arc::new(Mutex::new(FaultRules::default()));
    let delay_started = Arc::new(Semaphore::new(0));
    let task_rules = Arc::clone(&rules);
    let task_started = Arc::clone(&delay_started);

    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => {
                    break;
                }
                accepted = listener.accept() => {
                    match accepted {
                        Ok((client, _remote_addr)) => {
                            let rules = Arc::clone(&task_rules);
                            let started = Arc::clone(&task_started);
                            tokio::spawn(handle_connection(
                                client,
                                upstream_port,
                                rules,
                                started,
                            ));
                        }
                        Err(_) => {
                            // 监听器异常：显式结束 accept 循环
                            break;
                        }
                    }
                }
            }
        }
    });

    FaultProxy {
        port,
        rules,
        delay_started,
        shutdown: shutdown_tx,
    }
}

enum RequestAction {
    Forward {
        drop_response_id: Option<String>,
        delay: Option<Duration>,
    },
    DropConnection,
}

fn take_one(map: &mut HashMap<String, usize>, key: &str) -> bool {
    let Some(remaining) = map.get_mut(key).map(|n| {
        *n = n.saturating_sub(1);
        *n
    }) else {
        return false;
    };
    if remaining == 0 {
        map.remove(key);
    }
    true
}

fn classify_request(text: &str, rules: &Arc<Mutex<FaultRules>>) -> RequestAction {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return RequestAction::Forward {
            drop_response_id: None,
            delay: None,
        };
    };
    let Some(method) = value.get("method").and_then(Value::as_str) else {
        return RequestAction::Forward {
            drop_response_id: None,
            delay: None,
        };
    };
    let Ok(mut guard) = rules.lock() else {
        return RequestAction::Forward {
            drop_response_id: None,
            delay: None,
        };
    };
    if take_one(&mut guard.drop_counts, method) {
        return RequestAction::DropConnection;
    }
    let drop_response_id = take_one(&mut guard.drop_response_counts, method).then(|| {
        value
            .get("id")
            .map(Value::to_string)
            .unwrap_or_else(|| "null".to_string())
    });
    let delay = guard.delays.remove(method);
    RequestAction::Forward {
        drop_response_id,
        delay,
    }
}

fn is_dropped_response(text: &str, pending: &mut HashSet<String>) -> bool {
    if pending.is_empty() {
        return false;
    }
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return false;
    };
    let Some(id) = value.get("id") else {
        return false;
    };
    pending.remove(&id.to_string())
}

/// 处理单个客户端连接：与上游建立 WebSocket 后双向转发帧。
async fn handle_connection(
    client: tokio::net::TcpStream,
    upstream_port: u16,
    rules: Arc<Mutex<FaultRules>>,
    delay_started: Arc<Semaphore>,
) {
    let client_ws = match tokio_tungstenite::accept_async(client).await {
        Ok(ws) => ws,
        Err(_) => return,
    };

    let upstream_url = format!("ws://127.0.0.1:{upstream_port}/ws");
    let upstream_ws = match tokio_tungstenite::connect_async(upstream_url).await {
        Ok((ws, _response)) => ws,
        Err(_) => return,
    };

    let (mut client_tx, mut client_rx) = client_ws.split();
    let (mut upstream_tx, mut upstream_rx) = upstream_ws.split();
    let mut pending_response_drops: HashSet<String> = HashSet::new();

    loop {
        tokio::select! {
            client_frame = client_rx.next() => {
                match client_frame {
                    Some(Ok(Message::Text(text))) => {
                        let (drop_response_id, delay) = match classify_request(&text, &rules) {
                            RequestAction::DropConnection => break,
                            RequestAction::Forward { drop_response_id, delay } => {
                                (drop_response_id, delay)
                            }
                        };
                        if let Some(id) = drop_response_id {
                            pending_response_drops.insert(id);
                        }
                        if let Some(delay) = delay {
                            delay_started.add_permits(1);
                            tokio::time::sleep(delay).await;
                        }
                        if upstream_tx.send(Message::Text(text)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(frame))) => {
                        if upstream_tx.send(Message::Close(frame)).await.is_err() {
                            break;
                        }
                        break;
                    }
                    Some(Ok(frame)) => {
                        if upstream_tx.send(frame).await.is_err() {
                            break;
                        }
                    }
                    Some(Err(_)) => break,
                    None => break,
                }
            }
            upstream_frame = upstream_rx.next() => {
                match upstream_frame {
                    Some(Ok(Message::Text(text))) => {
                        if is_dropped_response(&text, &mut pending_response_drops) {
                            // 故障注入命中：内核已处理请求，但响应不回传且连接关闭。
                            break;
                        }
                        if client_tx.send(Message::Text(text)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(frame))) => {
                        if client_tx.send(Message::Close(frame)).await.is_err() {
                            break;
                        }
                        break;
                    }
                    Some(Ok(frame)) => {
                        if client_tx.send(frame).await.is_err() {
                            break;
                        }
                    }
                    Some(Err(_)) => break,
                    None => break,
                }
            }
        }
    }
}
