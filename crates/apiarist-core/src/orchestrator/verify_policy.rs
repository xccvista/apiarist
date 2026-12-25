//! 任务核对纯策略：机器硬判据与重试退避账本规则（ADR 0041 D1/D3，无副作用便于单测）。

use crate::state::TaskRow;
use serde_json::Value;

pub(super) const MAX_VERIFY_ATTEMPTS: u32 = 3;
const VERIFY_BACKOFF_MS: [i64; 2] = [5_000, 15_000];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct VerifyRetry {
    pub attempts: u32,
    pub next_at_ms: i64,
    pub stalled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FailureOutcome {
    ScheduledRetry,
    Exhausted,
}

pub(super) fn ledger_key(task_id: &str, epoch: i64) -> String {
    format!("{task_id}:{epoch}")
}

pub(super) fn can_dispatch_at(retry: Option<&VerifyRetry>, now_ms: i64) -> bool {
    match retry {
        None => true,
        Some(r) => !r.stalled && now_ms >= r.next_at_ms,
    }
}

pub(super) fn record_failure(retry: &mut VerifyRetry, now_ms: i64) -> FailureOutcome {
    retry.attempts = retry.attempts.saturating_add(1);
    if retry.attempts >= MAX_VERIFY_ATTEMPTS {
        retry.stalled = true;
        return FailureOutcome::Exhausted;
    }
    let delay = VERIFY_BACKOFF_MS
        .get((retry.attempts - 1) as usize)
        .copied()
        .unwrap_or(15_000);
    retry.next_at_ms = now_ms.saturating_add(delay);
    FailureOutcome::ScheduledRetry
}

/// 机器硬判据（ADR 0041 D1）：返回 `Some(原因)` 表示必须直接判 `failed`，
/// 不进入模型核对、也不受模型结论翻案。空证据判败保持 FR-ORCH-26。
pub(super) fn machine_reject_reason(task: &TaskRow) -> Option<String> {
    let claim_ok = match &task.claim {
        Some(Value::String(s)) => !s.trim().is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
        Some(Value::Null) | None => false,
        Some(_) => true,
    };
    if !claim_ok {
        return Some("完成声明为空，不能进入 verified".to_string());
    }
    let result_failed = task
        .claim
        .as_ref()
        .and_then(|c| c.get("status"))
        .and_then(Value::as_str)
        == Some("failed");
    if result_failed {
        return Some("执行结果为 failed，不能进入 verified".to_string());
    }
    let evidence = task
        .evidence
        .as_ref()
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if evidence.is_empty() {
        return Some("无证据：完成是声称不是返回值".to_string());
    }
    if task.kind == "command" {
        for item in evidence {
            let data = item.get("data");
            let timed_out = item.get("timed_out").and_then(Value::as_bool) == Some(true)
                || data
                    .and_then(|d| d.get("timed_out"))
                    .and_then(Value::as_bool)
                    == Some(true);
            if timed_out {
                return Some("命令执行超时，不能进入 verified".to_string());
            }
            let code = item.get("exit_code").and_then(Value::as_i64).or_else(|| {
                data.and_then(|d| d.get("exit_code"))
                    .and_then(Value::as_i64)
            });
            if let Some(c) = code {
                if c != 0 {
                    return Some(format!(
                        "命令退出码非零（exit_code={c}），不能进入 verified"
                    ));
                }
            }
            let item_failed = item.get("status").and_then(Value::as_str) == Some("failed");
            if item_failed {
                return Some("命令证据状态为 failed，不能进入 verified".to_string());
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn base_task(kind: &str) -> TaskRow {
        TaskRow {
            id: "t".into(),
            scope_id: "s".into(),
            project_id: "default".into(),
            epoch: 1,
            description: None,
            title: "核对对象".into(),
            model: None,
            role: None,
            kind: kind.into(),
            command: None,
            ask: None,
            status: "verifying".into(),
            lease_until: None,
            budget_remaining_ms: None,
            watchdog: "normal".into(),
            claim: Some(json!({"status": "succeeded", "text": "完成"})),
            evidence: Some(json!([{"status": "succeeded", "data": {"exit_code": 0}}])),
            verdict: None,
            artifacts: None,
            parent_session_id: None,
            created_at: 0,
            updated_at: 0,
        }
    }

    #[test]
    fn retry_backoff_waits_5s_then_15s_then_stalls_at_third_failure() {
        let mut r = VerifyRetry::default();
        assert!(can_dispatch_at(None, 0), "无账本记录时应立即可派发");

        let o1 = record_failure(&mut r, 1_000);
        assert_eq!(o1, FailureOutcome::ScheduledRetry, "首次失败排退避而非挂起");
        assert!(
            !can_dispatch_at(Some(&r), 5_999),
            "5s 退避窗口内不得提前派发"
        );
        assert!(can_dispatch_at(Some(&r), 6_000), "满 5s 后允许第 2 次尝试");

        let o2 = record_failure(&mut r, 6_000);
        assert_eq!(o2, FailureOutcome::ScheduledRetry, "第二次失败仍排退避");
        assert!(
            !can_dispatch_at(Some(&r), 20_999),
            "15s 退避窗口内不得提前派发"
        );
        assert!(
            can_dispatch_at(Some(&r), 21_000),
            "满 15s 后允许第 3 次尝试"
        );

        let o3 = record_failure(&mut r, 21_000);
        assert_eq!(o3, FailureOutcome::Exhausted, "第 3 次失败应耗尽转挂起");
        assert!(r.stalled, "stalled 标记置位");
        assert!(!can_dispatch_at(Some(&r), 1_000_000), "挂起后不再自动派发");
    }

    #[test]
    fn command_nonzero_or_timeout_rejected_even_when_claim_says_succeeded() {
        let mut forged = base_task("command");
        forged.evidence =
            Some(json!([{"status": "succeeded", "data": {"exit_code": 7, "timed_out": false}}]));
        let reason = machine_reject_reason(&forged).unwrap_or_default();
        assert!(
            reason.contains("exit_code=7"),
            "非零退出码须给出明确原因: {reason}"
        );

        forged.evidence = Some(json!([{"exit_code": 0, "timed_out": true}]));
        let t_reason = machine_reject_reason(&forged).unwrap_or_default();
        assert!(
            t_reason.contains("超时"),
            "顶层 timed_out=true 也必须判超时: {t_reason}"
        );

        forged.evidence = Some(json!([{"data": {"exit_code": 0, "timed_out": false}}]));
        assert!(
            machine_reject_reason(&forged).is_none(),
            "退出码 0 未超时不触发机器拒绝"
        );
    }
}
