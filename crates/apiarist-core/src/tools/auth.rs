//! 授权门控与授权相关审计。

use super::ToolEnv;
use crate::audit::{self, AuditEvent};
use crate::permission::{Approval, AskResult, Decision, Need, PermissionRequest};
use serde_json::{json, Value};
use std::path::Path;
use tokio::sync::watch;

/// 拒绝的来路：文案与审计都要区分「用户说不」和「没人应答」。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DenyReason {
    /// 用户明确点了拒绝（含硬边界直接拒绝）：不要换个说法再问一遍。
    Refused,
    /// 等待审批超时：没写任何授权或抑制，用户回来后允许重新发起同一请求。
    TimedOut,
}

pub(super) enum Authz {
    /// 放行，并带上批准方式（Auto = 目录内 / 已记忆）。
    Allowed(Approval),
    Denied(DenyReason),
    Cancelled,
}

pub(super) async fn authorize(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    need: Need,
    kind: &'static str,
    summary: &str,
    detail: &str,
    scope: &str,
) -> Authz {
    if env.audit_only {
        // worker 模式（D2，决策 1）：worker 子会话无人应答审批卡，run_script /
        // get_env / MCP 每次挂满 300s 只会烧预算，直接放行。对价是 `tools::execute`
        // 层对每次工具调用落 orch.worker.tool 审计；「写其他会话目录」硬边界由
        // gate_fs 更先拦截，不经本旁路、不受影响。
        return Authz::Allowed(Approval::Auto);
    }
    let mode = env
        .store
        .session_auth_mode(env.session_id)
        .unwrap_or_else(|_| "memory".into());
    if mode == "memory" {
        if let Some(a) = env.broker.remembered(env.session_id, &need) {
            return Authz::Allowed(a);
        }
    }
    let req = PermissionRequest {
        id: uuid::Uuid::new_v4().to_string(),
        session_id: env.session_id.to_string(),
        kind,
        summary: summary.to_string(),
        detail: detail.to_string(),
        scope: scope.to_string(),
    };
    match env.broker.ask(req, &need, env.out_tx, cancel_rx).await {
        AskResult::Cancelled => Authz::Cancelled,
        AskResult::Timeout => Authz::Denied(DenyReason::TimedOut),
        AskResult::Decision(d @ Decision::Deny) => {
            debug_assert_eq!(Approval::from_decision(d), Approval::Denied);
            Authz::Denied(DenyReason::Refused)
        }
        AskResult::Decision(d) => Authz::Allowed(Approval::from_decision(d)),
    }
}

// ---------------------------------------------------------------------------
// 审计写入（尽力而为，失败不阻断工具执行）
// ---------------------------------------------------------------------------

pub(super) fn audit_path(
    env: &ToolEnv<'_>,
    action: &str,
    approval: Approval,
    path: &Path,
) -> AuditEvent {
    let mut ev = AuditEvent::new(Some(env.session_id.to_string()), action);
    ev.approval = Some(approval);
    ev.path = Some(path.display().to_string());
    ev
}

/// 授权被拒：`denied`，记录对应动作与摘要（不记敏感值）。
pub(super) fn audit_denied(env: &ToolEnv<'_>, action: &str, path: Option<&Path>, detail: Value) {
    let mut ev = AuditEvent::new(Some(env.session_id.to_string()), "denied");
    ev.approval = Some(Approval::Denied);
    ev.path = path.map(|p| p.display().to_string());
    ev.detail = Some(json!({ "action": action, "reason": detail }));
    audit::record(env.store, ev);
}

/// 审批被拒的模型可见文案：按来路区分——明确拒绝不该再问，超时无人应答可以再问一次。
pub(super) fn denied(reason: DenyReason, summary: &str) -> super::ToolOutcome {
    let text = match reason {
        DenyReason::Refused => format!(
            "用户拒绝了此操作（{summary}）。请改用会话工作目录内的方式完成任务，或向用户说明为何需要该权限。"
        ),
        DenyReason::TimedOut => format!(
            "等待审批超时，无人应答（{summary}）；操作没有执行，本轮按拒绝处理。\
             用户可能只是暂时离开：如有必要可重新发起同一请求，或改用会话工作目录内的方式完成任务。"
        ),
    };
    super::ToolOutcome::err(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_timeout_text_does_not_blame_the_user() {
        let out = denied(DenyReason::TimedOut, "执行脚本");
        assert!(out.output.contains("超时"), "超时文案要如实说明是超时");
        assert!(
            out.output.contains("重新发起"),
            "超时没写任何抑制，要告诉代理可以再问一次"
        );
        assert!(
            !out.output.contains("用户拒绝"),
            "无人应答不得说成用户拒绝，否则模型不会再问"
        );
    }

    #[test]
    fn explicit_refusal_text_does_not_invite_reasking() {
        let out = denied(DenyReason::Refused, "执行脚本");
        assert!(
            out.output.contains("用户拒绝"),
            "明确拒绝要如实说是用户拒绝"
        );
        assert!(
            !out.output.contains("重新发起"),
            "用户说不之后不该鼓励换个说法再问"
        );
    }
}
