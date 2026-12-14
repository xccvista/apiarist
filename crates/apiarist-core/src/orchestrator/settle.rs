//! worker 执行结果的收敛：产物落库、声明提交与终态事件。
//!
//! 从 `dispatch` 抽出（2026-12-09，交付目录结构化波，行数预算）：dispatch 主体
//! 负责「准备 → 执行」，这里负责「收敛」。纯搬移，逻辑零改动——唯一的参数化是
//! worker 会话 id 由外部映射好传入（原来在 payload 里现取 `s.id.clone()`）。

use crate::logging::LogErr;
use crate::state::{TaskEventInput, TaskRow};
use crate::worker::WorkOutcome;
use serde_json::{json, Value};

use super::types::Orchestrator;

impl Orchestrator {
    /// C4 幂等判定：该 receipt 键是否已登记（task_events 去重键）。
    fn receipt_already_recorded(&self, receipt_key: &str) -> bool {
        self.store.task_event_exists(receipt_key).unwrap_or(false)
    }

    /// worker 执行结果收敛：成功则产物逐个落库并提交完成声明，失败落 failed 终态。
    pub(super) fn settle_execution(
        &self,
        task: &TaskRow,
        result: &anyhow::Result<WorkOutcome>,
        worker_session_id: Option<String>,
    ) {
        match result {
            Ok(out) => {
                // C4 消费确认：幂等键 = 任务 + 代际。同一代际的重复收敛
                //（重试 / 双路径竞态）只受理一次：产物、receipt、claimed
                // 全部跳过，不重复落库。
                let receipt_key = format!("receipt-{}-{}", task.id, task.epoch);
                if self.receipt_already_recorded(&receipt_key) {
                    return;
                }
                // 产物（全文 / 有界摘录）逐个落 artifacts；claim/evidence 只放
                // TaskResult 的摘要与元数据，大输出不整体进库、不进事件。
                for artifact in &out.result.artifacts {
                    self.store
                        .append_task_artifact(&task.id, artifact)
                        .ignore_with_log("任务产物补记");
                }
                let claim = out.result.claim();
                let evidence = out.result.evidence();
                // receipt 是受理凭证，claimed 是进入核对的流转，分开记。
                self.emit(TaskEventInput {
                    project_id: &task.project_id,
                    scope_id: Some(&task.scope_id),
                    task_id: Some(&task.id),
                    kind: "task.receipt",
                    category: "control",
                    message: "worker 产出已被编排受理（幂等键已登记）",
                    payload: Some(&json!({
                        "receiptKey": receipt_key,
                        "model": out.result.data.get("model").cloned().unwrap_or(Value::Null),
                        "workerSessionId": worker_session_id,
                    })),
                    dedupe_key: Some(&receipt_key),
                })
                .ignore_with_log("编排事件补记");
                match self.store.submit_claim(&task.id, &claim, &evidence) {
                    Ok(true) => {
                        self.emit(TaskEventInput {
                            project_id: &task.project_id,
                            scope_id: Some(&task.scope_id),
                            task_id: Some(&task.id),
                            kind: "task.claimed",
                            category: "control",
                            message: "worker 已提交完成声明与证据，等待语义核对",
                            payload: Some(&json!({
                                "model": out.result.data.get("model").cloned().unwrap_or(Value::Null),
                                "claim": claim,
                                "workerSessionId": worker_session_id,
                            })),
                            dedupe_key: Some(&format!("worker-claim-{}-{}", task.id, task.epoch)),
                        })
                        .ignore_with_log("编排事件补记");
                    }
                    Ok(false) => {
                        self.emit(TaskEventInput {
                            project_id: &task.project_id,
                            scope_id: Some(&task.scope_id),
                            task_id: Some(&task.id),
                            kind: "task.late_artifact",
                            category: "fence",
                            message: "worker 完成时任务已终态：产物保留，声明不生效",
                            payload: Some(&json!(out.result)),
                            dedupe_key: Some(&format!("worker-late-{}-{}", task.id, task.epoch)),
                        })
                        .ignore_with_log("编排事件补记");
                    }
                    Err(e) => eprintln!("worker 提交声明失败: {e}"),
                }
            }
            Err(e) => self.fail_execution(task, e.to_string()),
        }
    }
}
