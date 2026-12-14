//! 编排调度器：收敛唤醒的收敛侧（台账 D9）。
//!
//! 唤醒凭据（wake_outbox 行）由 `Store::converge_scope` 与 scope 终态**同事务**落库；
//! 本模块只管「无收件人」的兜底：`notify_session` 为空时写收件箱 + 内核 warn，
//! **绝不静默丢弃**（§5 第 2 条裁定）。投递——让收件人会话真的起一轮——由
//! `endpoint::wake` 的 relay 消费 wake_outbox，不在调度器内发起模型轮次。

use crate::logging::LogErr;
use crate::state::{InboxItemInput, ScopeRow};
use serde_json::json;

use super::types::Orchestrator;

impl Orchestrator {
    /// 收敛但无收件人：收件箱登记 + warn。收件箱是呈现层补偿，失败只告警不打断调度。
    pub(super) fn record_no_recipient(&self, scope: &ScopeRow, status: &str) {
        log::warn!("编排 {} 无通知收件人，仅进收件箱", scope.id);
        let reason = "notify_session 为空；收敛结果可在编排页或 orch_status 查看";
        let payload = json!({
            "action": "orchestration.scope",
            "scopeId": scope.id,
            "status": status,
        });
        self.store
            .create_inbox_item(InboxItemInput {
                project_id: &scope.project_id,
                session_id: None,
                kind: "notice",
                title: &format!("编排已收敛但无唤醒收件人：{}", scope.name),
                reason: Some(reason),
                risk: "low",
                payload: Some(&payload),
                source: Some("orchestration.wake"),
            })
            .ignore_with_log("收敛无收件人的收件箱登记");
    }
}
