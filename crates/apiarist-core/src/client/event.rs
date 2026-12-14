//! 事件驱动客户端（GUI 用）：后台线程持有长连接，UI 线程发命令、收事件。

use anyhow::{anyhow, Result};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};

use super::connection::{connect_and_handshake, reconnect_delay, serve_connection};
use super::endpoint::endpoint_info;

/// 内核推送过来的事件。
#[derive(Debug, Clone)]
pub enum KernelEvent {
    /// 首次握手成功，通道可用（视图应加载全量快照）。
    Ready,
    /// 断线后自动重连成功（视图应按事件游标增量恢复，不重载全量快照）。
    Reconnected,
    /// 内核推送的通知（如 `session/update` 的流式增量）。
    Notification { method: String, params: Value },
    /// 连接断开；`reason` 用于界面展示。
    Disconnected { reason: String },
}

/// UI 线程 → 后台线程的一条命令。
pub(super) enum ClientCommand {
    Call {
        method: String,
        params: Value,
        reply: oneshot::Sender<Result<Value, String>>,
    },
}

/// 事件驱动客户端：后台线程持有 WS 长连接，UI 线程发命令、收事件。
///
/// **为什么要后台线程**：内核连接跑在 tokio runtime 上（TCP/TLS 需要 reactor），
/// 而 GUI 是单线程即时模式渲染，两者的执行模型不能混在一起。后台线程用一个
/// current-thread runtime 承载连接，UI 线程只通过通道与之交互。
///
/// **请求按 id multiplex**：发出后立即登记 pending，响应按 id 匹配回投；
/// 流式回复期间也能并发发请求（否则 `session/cancel` 会排在长任务后面，停止失效）。
/// 通知实时转发到事件通道。
#[derive(Clone)]
pub struct EventClient {
    cmd_tx: mpsc::UnboundedSender<ClientCommand>,
}

impl EventClient {
    /// 连接本机内核并在后台线程维持长连接。
    ///
    /// 返回 `(客户端, 事件流)`；握手失败会以 [`KernelEvent::Disconnected`] 的形式出现在事件流里。
    ///
    /// # Errors
    ///
    /// - 端点信息不可用（内核未运行 / 端点文件缺失）——在启动后台线程前先校验，
    ///   让调用方拿到立即可处理的错误；连接后的断线则通过事件流中的
    ///   [`KernelEvent::Disconnected`] 通知，不再从本函数返回。
    pub fn spawn() -> Result<(Self, mpsc::UnboundedReceiver<KernelEvent>)> {
        // 启动时先校验一次端点，让调用方拿到立即可操作的错误；重连时再重新读取。
        endpoint_info()?;
        let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<ClientCommand>();
        let (ev_tx, ev_rx) = mpsc::unbounded_channel::<KernelEvent>();

        std::thread::Builder::new()
            .name("apiarist-kernel-client".into())
            .spawn(move || {
                let rt = match tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                {
                    Ok(rt) => rt,
                    Err(e) => {
                        // 通知路径：UI 侧收不到这条也只是少一条状态提示，刻意静默。
                        let _ = ev_tx.send(KernelEvent::Disconnected {
                            reason: format!("后台运行时创建失败: {e}"),
                        });
                        return;
                    }
                };
                rt.block_on(async move {
                    let mut next_id: u64 = 0;
                    let mut attempt = 0u32;
                    let mut ever_ready = false;
                    loop {
                        match connect_and_handshake(&mut next_id).await {
                            Ok((sink, stream)) => {
                                attempt = 0;
                                let ready = if ever_ready {
                                    KernelEvent::Reconnected
                                } else {
                                    KernelEvent::Ready
                                };
                                if ev_tx.send(ready).is_err() {
                                    return;
                                }
                                ever_ready = true;
                                let reason = serve_connection(
                                    sink, stream, &mut cmd_rx, &ev_tx, &mut next_id,
                                )
                                .await;
                                if ev_tx
                                    .send(KernelEvent::Disconnected { reason })
                                    .is_err()
                                {
                                    return;
                                }
                            }
                            Err(reason) => {
                                if ev_tx
                                    .send(KernelEvent::Disconnected { reason })
                                    .is_err()
                                {
                                    return;
                                }
                            }
                        }
                        if cmd_rx.is_closed() {
                            return;
                        }
                        let delay = reconnect_delay(attempt);
                        attempt = attempt.saturating_add(1);
                        let sleep = tokio::time::sleep(delay);
                        tokio::pin!(sleep);
                        // 退避期间仍接收命令：让离线调用立即失败，而不是挂到重连完成。
                        loop {
                            tokio::select! {
                                _ = &mut sleep => break,
                                cmd = cmd_rx.recv() => {
                                    match cmd {
                                        Some(ClientCommand::Call { reply, .. }) => {
                                            if reply.send(Err("内核连接已断开，正在重连".into())).is_err() {
                                                // 调用方已放弃等待；继续处理下一条命令。
                                            }
                                        }
                                        None => return,
                                    }
                                }
                            }
                        }
                    }
                });
            })
            .map_err(|e| anyhow!("无法启动内核连接线程: {e}"))?;

        Ok((EventClient { cmd_tx }, ev_rx))
    }

    /// 发起一次请求并等待响应。
    ///
    /// 内核推送的通知不经过这里，而是从事件流返回。
    ///
    /// # Errors
    ///
    /// - 命令通道已关闭或响应回传通道断裂（`内核连接已断开`）；
    /// - 内核返回错误（`{e}` 透传内核错误文案）。
    pub async fn call(&self, method: &str, params: Value) -> Result<Value> {
        let (tx, rx) = oneshot::channel();
        self.cmd_tx
            .send(ClientCommand::Call {
                method: method.to_string(),
                params,
                reply: tx,
            })
            .map_err(|_| anyhow!("内核连接已断开"))?;
        match rx.await {
            Ok(Ok(v)) => Ok(v),
            Ok(Err(e)) => Err(anyhow!("{e}")),
            Err(_) => Err(anyhow!("内核连接已断开")),
        }
    }
}
