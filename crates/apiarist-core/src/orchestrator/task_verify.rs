//! 任务级核对派发与结算（ADR 0041 D1–D4）：机器硬判据 → 无模型分流 / 限次退避 LLM 核对 →
//! 方案 A 挂起或原子快照收口。合并窗口核对在 `verification.rs`，两者职责分离。

use crate::logging::LogErr;
use crate::state::{ScopeRow, TaskEventInput, TaskRow};
use crate::sync_ext::MutexExt;
use crate::worker::VerifyVerdict;
use serde_json::{json, Value};
use std::sync::Arc;

use super::consts::DEFAULT_LEASE_MS;
use super::outbox::spawn_lease_keeper;
use super::types::Orchestrator;
use super::verify_policy::{
    can_dispatch_at, ledger_key, machine_reject_reason, record_failure, FailureOutcome, VerifyRetry,
};

impl Orchestrator {
    /// 推进一个 `verifying` 任务。`now` 由调用方注入毫秒时间戳，便于确定性测试退避窗口。
    pub(super) fn advance_verification(
        self: &Arc<Self>,
        task: &TaskRow,
        scope: &ScopeRow,
        now: i64,
    ) {
        let Ok(Some((raw_claim, raw_ev))) = self.store.task_material_raw(&task.id) else {
            return;
        };
        let snap = (raw_claim.as_deref(), raw_ev.as_deref());

        // 1) 机器硬判据：不依赖模型，任何 worker 状态都执行且模型不可翻案。
        if let Some(reason) = machine_reject_reason(task) {
            self.settle_verifying(
                task,
                "failed",
                &reason,
                json!({ "harness": "deterministic", "verdict": "fail", "machineGate": true }),
                &format!("machine-verify-{}-{}-failed", task.id, task.epoch),
                snap,
            );
            return;
        }

        // 2) 无可用核对模型：command 退出码 0 保留确定性通过；llm 挂起等待而不自动 pass。
        let can_llm = self
            .worker
            .as_ref()
            .map(|w| w.can_verify(task))
            .unwrap_or(false);
        if !can_llm {
            if task.kind == "command" {
                let evidence = task
                    .evidence
                    .as_ref()
                    .and_then(Value::as_array)
                    .map(|a| a.len())
                    .unwrap_or(0);
                self.settle_verifying(
                    task,
                    "verified",
                    &format!("机械验证通过（{evidence} 条证据）"),
                    json!({ "evidence": evidence, "harness": "deterministic" }),
                    &format!("harness-{}-{}-verified", task.id, task.epoch),
                    snap,
                );
            } else {
                self.emit(TaskEventInput {
                    project_id: &task.project_id,
                    scope_id: Some(&task.scope_id),
                    task_id: Some(&task.id),
                    kind: "task.verify_waiting",
                    category: "control",
                    message: "无可用核对模型，任务保持核对中、未自动放行；恢复核对端点后自动核对",
                    payload: Some(&json!({ "kind": task.kind })),
                    dedupe_key: Some(&format!("verify-waiting-{}-{}", task.id, task.epoch)),
                })
                .ignore_with_log("核对等待事件补记");
            }
            return;
        }

        // 3) 有可用核对模型：查重试账本（退避窗口内或已 stalled 直接跳过）与在途去重。
        {
            let ledger = self.verify_ledger.lock_recover();
            if !can_dispatch_at(ledger.get(&ledger_key(&task.id, task.epoch)), now) {
                return;
            }
        }
        let Some(worker) = self.worker.clone() else {
            return;
        };
        {
            let mut set = self.verifying.lock_recover();
            if !set.insert(task.id.clone()) {
                return;
            }
        }
        let engine = self.clone();
        let task_owned = task.clone();
        let scope_owned = scope.clone();
        tokio::spawn(async move {
            let heartbeat = spawn_lease_keeper(
                engine.store.clone(),
                task_owned.id.clone(),
                task_owned.epoch,
                &["verifying"],
                DEFAULT_LEASE_MS,
            );
            let result = worker.verify(&task_owned, &scope_owned).await;
            heartbeat.abort();
            engine.verifying.lock_recover().remove(&task_owned.id);
            let snap = (raw_claim.as_deref(), raw_ev.as_deref());
            match result {
                Ok(v) if v.verdict == VerifyVerdict::Pass => {
                    engine.settle_verifying(
                        &task_owned,
                        "verified",
                        &v.reason,
                        json!({
                            "harness": "llm", "model": v.model, "verdict": "pass",
                            "independent": v.independent, "reviewFallbackReason": v.review_fallback_reason,
                        }),
                        &format!("llm-verify-{}-{}-verified", task_owned.id, task_owned.epoch),
                        snap,
                    );
                }
                Ok(v) if v.verdict == VerifyVerdict::Fail => {
                    engine.settle_verifying(
                        &task_owned,
                        "failed",
                        &v.reason,
                        json!({
                            "harness": "llm", "model": v.model, "verdict": "fail",
                            "independent": v.independent, "reviewFallbackReason": v.review_fallback_reason,
                        }),
                        &format!("llm-verify-{}-{}-failed", task_owned.id, task_owned.epoch),
                        snap,
                    );
                }
                Ok(v) => {
                    engine.record_verify_failure(&task_owned, "unknown", &v.reason, Some(&v.model));
                }
                Err(e) => {
                    engine.record_verify_failure(&task_owned, "error", &e.to_string(), None);
                }
            }
        });
    }

    /// 原子条件终态收口：只有快照仍匹配且状态仍 `verifying` 才落库并发终态事件；
    /// 成功或机器判终态后同步清掉重试账本。
    pub(super) fn settle_verifying(
        &self,
        task: &TaskRow,
        status: &str,
        message: &str,
        payload: Value,
        dedupe_key: &str,
        snap: (Option<&str>, Option<&str>),
    ) {
        match self.store.finish_verifying_if_snapshot(
            &task.id,
            status,
            Some(status),
            task.epoch,
            snap.0,
            snap.1,
        ) {
            Ok(true) => {
                self.verify_ledger
                    .lock_recover()
                    .remove(&ledger_key(&task.id, task.epoch));
                self.emit(TaskEventInput {
                    project_id: &task.project_id,
                    scope_id: Some(&task.scope_id),
                    task_id: Some(&task.id),
                    kind: if status == "verified" {
                        "task.verified"
                    } else {
                        "task.failed"
                    },
                    category: "terminal",
                    message,
                    payload: Some(&payload),
                    dedupe_key: Some(dedupe_key),
                })
                .ignore_with_log("核对终态事件补记");
            }
            Ok(false) => {
                // 期间已被取消或人工裁决：不覆盖，也不补发终态事件。
                self.verify_ledger
                    .lock_recover()
                    .remove(&ledger_key(&task.id, task.epoch));
            }
            Err(e) => log::warn!("核对终态原子写入失败（task={}）: {e}", task.id),
        }
    }

    /// 记录一次未得出有效裁定（`unknown` 或 `Err`）的失败：限次退避，耗尽置 `stalled`。
    pub(super) fn record_verify_failure(
        &self,
        task: &TaskRow,
        cause: &str,
        reason: &str,
        model: Option<&str>,
    ) {
        // 迟到守卫：核对在途期间任务可能已被人工裁决、取消或重开（epoch 变化），
        // 此时快照已失效，不得再写退避账本或发“任务保持核对中”类事件。
        match self.store.get_task(&task.id) {
            Err(e) => {
                log::warn!("核对失败记录前查询任务状态出错（task={}）: {e}", task.id);
                return;
            }
            Ok(None) => {
                self.verify_ledger
                    .lock_recover()
                    .remove(&ledger_key(&task.id, task.epoch));
                return;
            }
            Ok(Some(cur)) => {
                if cur.status != "verifying" || cur.epoch != task.epoch {
                    self.verify_ledger
                        .lock_recover()
                        .remove(&ledger_key(&task.id, task.epoch));
                    return;
                }
            }
        }
        let now_ms = chrono::Utc::now().timestamp_millis();
        let (attempts, outcome, next_at_ms) = {
            let mut ledger = self.verify_ledger.lock_recover();
            let entry = ledger
                .entry(ledger_key(&task.id, task.epoch))
                .or_insert_with(VerifyRetry::default);
            let outcome = record_failure(entry, now_ms);
            (entry.attempts, outcome, entry.next_at_ms)
        };
        if outcome == FailureOutcome::Exhausted {
            self.emit(TaskEventInput {
                project_id: &task.project_id,
                scope_id: Some(&task.scope_id),
                task_id: Some(&task.id),
                kind: "task.verify_stalled",
                category: "control",
                message: "多次核对未得出可靠结论（结果不确定或核对端点异常），已暂停自动重试；任务仍处核对中，请人工裁决 verified 或 failed",
                payload: Some(&json!({
                    "attempts": attempts, "cause": cause, "reason": reason, "model": model,
                })),
                dedupe_key: Some(&format!("verify-stalled-{}-{}", task.id, task.epoch)),
            })
            .ignore_with_log("核对挂起事件补记");
        } else {
            self.emit(TaskEventInput {
                project_id: &task.project_id,
                scope_id: Some(&task.scope_id),
                task_id: Some(&task.id),
                kind: "task.verify_retry",
                category: "control",
                message: &format!(
                    "第 {attempts} 次核对未得出结论，已排入退避重试（任务保持核对中，未判失败）"
                ),
                payload: Some(&json!({
                    "attempts": attempts, "nextAtMs": next_at_ms,
                    "cause": cause, "reason": reason, "model": model,
                })),
                dedupe_key: Some(&format!(
                    "verify-retry-{}-{}-{attempts}",
                    task.id, task.epoch
                )),
            })
            .ignore_with_log("核对重试事件补记");
        }
    }
}
