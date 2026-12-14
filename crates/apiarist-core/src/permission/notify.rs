//! 权限：`permission/resolved` 通知的构造与多端广播（#139）。
//!
//! 内核的通知通道原本是**每连接**的：`permission/request` 只推给发起本轮 prompt 的那条
//! 连接，其它窗口靠重连时的 `permission/requests` 重建。因此「A 窗口点了允许、
//! B 窗口的卡片永久挂着」必须有一条进程内广播总线才能当场收敛。通道形状照编排 outbox
//! （`orchestrator/types.rs` 的 `out` + `subscribe()`），不自创第二套多播机制。

use serde_json::json;

use tokio::sync::broadcast;

use super::*;

/// 广播通道容量：权限终态是极低频事件，64 已远超一条会话线上同时在飞的请求数。
const NOTIFY_CAPACITY: usize = 64;

/// 新建广播通道（每个 [`Broker`] 实例一条）。
pub(crate) fn notify_channel() -> broadcast::Sender<String> {
    broadcast::channel(NOTIFY_CAPACITY).0
}

/// 构造 `permission/resolved` 通知帧。
///
/// `reason` 三档：`resolved`（客户端已裁定）、`timeout`（`APPROVAL_TIMEOUT_SECS` 无裁定，
/// 按拒绝处理）、`cancelled`（本轮取消，裁定作废）。`status` 是会话流 approval 卡应当
/// 落到的档位（`once`/`session`/`denied`/`timeout`/`cancelled`）：悬浮面板只按 `requestId`
/// 移除自己那条，会话流里的持久卡片则要改写档位，不能停在「等待确认」摆着死按钮（#50①）。
pub(crate) fn resolved_frame(request_id: &str, reason: &str, status: &str) -> String {
    json!({
        "jsonrpc": "2.0",
        "method": "permission/resolved",
        "params": { "requestId": request_id, "reason": reason, "status": status },
    })
    .to_string()
}

impl Broker {
    /// 订阅权限通知（每条 WS 连接一个接收端，与编排事件共用同一条 WS 通道）。
    pub fn subscribe(&self) -> broadcast::Receiver<String> {
        self.out.subscribe()
    }

    /// 把一帧通知广播给所有已连窗口。无订阅者不是失败：终态已落库，
    /// 窗口下次连上时 `permission/requests` 会把它重新拉齐。
    pub(crate) fn broadcast_notify(&self, frame: String) {
        if self.out.send(frame).is_err() {
            // 当前没有已连窗口，事实已在库里。
        }
    }
}
