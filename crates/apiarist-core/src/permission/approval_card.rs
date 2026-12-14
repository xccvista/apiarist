//! 权限：会话流里的 approval 卡（`kind="approval"` 消息）。
//!
//! 悬浮授权面板走 `permission/request` 通知，是瞬时的；会话流里这张卡是它在库中的
//! 持久投影——请求产生时落一行 pending，裁定 / 超时 / 取消**只改写同一行**（§26.1：
//! 同一 approvalId 幂等、终态走 UPDATE 不追加新行），重启后重连即可重建，不留僵尸卡。
//!
//! 字段名以视图既有渲染为准（`ui/app/message_card_simple.rs::approval_card_body`）：
//! `requestId` / `status` / `summary`|`detail` / `scope` / `expiresAt`。`status` 取值同样沿用视图
//! 已认识的档位：`pending` `once` `session` `denied` `timeout` `cancelled`。

use crate::logging::LogErr;
use crate::state::{MessageInput, Store};

use serde_json::{json, Value};

use super::{Decision, PermissionRequest};

/// 卡片正文的消息类型（v8 `messages.kind`）。
pub(crate) const APPROVAL_KIND: &str = "approval";

/// 卡片状态：等待用户裁定。
pub(crate) const CARD_PENDING: &str = "pending";
/// 已允许一次。
pub(crate) const CARD_ONCE: &str = "once";
/// 本会话已允许（写入授权记忆）。
pub(crate) const CARD_SESSION: &str = "session";
/// 用户拒绝。
pub(crate) const CARD_DENIED: &str = "denied";
/// `ask::APPROVAL_TIMEOUT_SECS` 内无裁定，按拒绝处理。
pub(crate) const CARD_TIMEOUT: &str = "timeout";
/// 本轮取消，裁定随之作废（视图独立显示「已取消」，与「已拒绝」分档）。
pub(crate) const CARD_CANCELLED: &str = "cancelled";

/// 裁定 → 卡片档位。视图 `approval_card_body` 认这三个值，其余一律显示「已拒绝」
/// （`timeout` / `cancelled` 由超时与取消路径直接写入，不走本函数）。
pub(crate) fn card_status_of(decision: Decision) -> &'static str {
    match decision {
        Decision::AllowOnce => CARD_ONCE,
        Decision::AllowSession => CARD_SESSION,
        Decision::Deny => CARD_DENIED,
    }
}

impl PermissionRequest {
    /// 幂等键（`messages.dedup_key`）。requestId 是 v4 UUID，全局唯一。
    pub(crate) fn card_dedup_key(&self) -> String {
        format!("approval:{}", self.id)
    }

    /// 卡片正文。`status` 之外的字段在请求产生时一次写定，终态只改 `status`。
    ///
    /// `expiresAt` 是 epoch 毫秒的截止时刻，由调用方（`ask()`）按内核的等待上限算出：
    /// 视图据此显示「还剩 N 秒」，自己不再复制秒数（#50①）。v25 之前落库的卡片没有这个
    /// 字段，视图对它们**不显示倒计时**——宁可不显示，也不拿本地时钟编一个假的截止时刻。
    pub(crate) fn card_payload(&self, status: &str, expires_at_ms: i64) -> Value {
        json!({
            "requestId": self.id,
            "sessionId": self.session_id,
            "kind": self.kind,
            "status": status,
            "summary": self.summary,
            "detail": self.detail,
            "scope": self.scope,
            "expiresAt": expires_at_ms,
        })
    }

    /// 请求产生时落 pending 卡。重复调用被唯一索引吸收（同一 requestId 只有一行）。
    ///
    /// 卡片只是投影：真正的授权事实是 `permission_requests` 那一行与内存 pending sender，
    /// 落库失败最多让会话流少一张卡，不该打断授权主流程，故按次要失败记日志。
    pub(crate) fn record_card(&self, store: &Store, expires_at_ms: i64) {
        let key = self.card_dedup_key();
        let content = self.card_payload(CARD_PENDING, expires_at_ms).to_string();
        store
            .add_message_typed(MessageInput {
                session_id: &self.session_id,
                role: "assistant",
                content: &content,
                usage: None,
                reasoning: None,
                tool_json: None,
                kind: APPROVAL_KIND,
                dedup_key: Some(&key),
            })
            .ignore_with_log("会话流 approval 卡落库");
    }

    /// 按 requestId 把卡片改写成终态。内核重启时清理上次遗留的 pending 卡走这条路
    /// （那时内存里已经没有对应的 [`PermissionRequest`]），reply / 超时 / 取消同理。
    ///
    /// 找不到行时只记日志——v20 之前的历史请求本就没有卡片。
    pub(crate) fn resolve_card_by_request_id(request_id: &str, store: &Store, status: &str) {
        Self::resolve_card_by_key(&format!("approval:{request_id}"), store, status);
    }

    fn resolve_card_by_key(key: &str, store: &Store, status: &str) {
        match store.set_approval_card_status(key, status) {
            Ok(true) => {}
            Ok(false) => log::debug!("approval 卡无处可改写（key={key}）"),
            Err(e) => log::warn!("approval 卡终态改写失败（key={key}）：{e}"),
        }
    }
}
