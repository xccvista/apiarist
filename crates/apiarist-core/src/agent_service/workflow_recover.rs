//! 提交幂等恢复：从内核既有编排按 tag 找回回执，不重复创建任务。
//!
//! 只认「任务数齐」的编排；知识路径是「空 scope → pause → 绑授权 → 逐条建任务 →
//! resume」，中途崩溃会留下任务不全或仍 paused 的半成品，必须停掉重来。
//!
//! 调用方必须已经持有该请求键的操作系统独占锁（见 `idempotency_claim`）：
//! 原持有者存活期间锁不会释放，因此「慢 RPC」不会被误判成残骸；
//! 只有持有者进程真正消失后锁才可用，此时再结合记录年龄判定残骸。

use super::error::ServiceError;
use super::idempotency::JournalRecord;
use super::service::AgentService;
use super::workflow_receipt::task_receipts;
use serde_json::{json, Value};

/// pending 记录由持锁者独占写入；调用方拿到操作系统锁即证明原持有者已退出，
/// 不需要再等时间陈旧窗口，直接进入内核探测即可。
pub(super) enum Recovery {
    /// 内核没有对应编排（或残缺 scope 已清理成功）：可以安全地重新提交。
    None,
    /// 记录仍然新鲜，或原持有者仍在原位：只等待，不清理。
    InProgress,
    /// 找到完整编排：按回执返回。
    Done(Value),
}

impl AgentService {
    /// 恢复判定：只有任务数与提交时的期望一致才算「已受理」。
    ///
    /// 旧记录没有 `expected_tasks` 时只能要求「至少有任务」，否则会把空 scope 当回执；
    /// 这种恢复在回执里显式标注，便于调用方复核。
    pub(super) fn is_complete_scope(expected: Option<usize>, tasks: usize) -> bool {
        match expected {
            Some(want) => tasks == want,
            None => tasks > 0,
        }
    }

    /// 调用方已持有该键的文件锁（原持有者进程已结束），再次核对记录年龄后做恢复判定。
    pub(super) async fn recover_submit(
        &mut self,
        key: &str,
        tag: &str,
        project_id: &str,
    ) -> Result<Recovery, ServiceError> {
        // 持锁后再读一次记录：原持有者可能在 begin 读到 pending 之后、释放锁之前写完 done。
        let current = self
            .journal
            .record(key)
            .map_err(|e| ServiceError::new("JOURNAL_ERROR", e.to_string()))?;
        let Some(current) = current else {
            return Ok(Recovery::None);
        };
        if current.is_done() {
            return Ok(Recovery::InProgress);
        }
        self.probe_stale_submit(&current, tag, project_id).await
    }

    async fn probe_stale_submit(
        &mut self,
        pending: &JournalRecord,
        tag: &str,
        project_id: &str,
    ) -> Result<Recovery, ServiceError> {
        let suffix = format!(" [ext:{tag}]");
        let res = self
            .rpc(
                "orchestration/scope/list",
                json!({ "projectId": project_id, "includeDeleted": true }),
            )
            .await?;
        let scopes: Vec<&Value> = res["scopes"]
            .as_array()
            .map(|rows| rows.iter().collect())
            .unwrap_or_default();
        let alive = |s: &Value| !matches!(s["status"].as_str(), Some("stopped" | "deleted"));
        // 优先用日志里记下的 scopeId：名称后缀只是兜底，重名或改名时不该影响判定。
        let scope = pending
            .scope_id
            .as_deref()
            .and_then(|id| scopes.iter().find(|s| s["id"].as_str() == Some(id)))
            .filter(|s| alive(s))
            .copied()
            .or_else(|| {
                scopes
                    .iter()
                    .copied()
                    .find(|s| s["name"].as_str().is_some_and(|n| n.ends_with(&suffix)) && alive(s))
            });
        let Some(scope) = scope else {
            return Ok(Recovery::None);
        };
        let scope_id = scope["id"].as_str().unwrap_or("").to_string();
        let tasks = self.list_scope_tasks(project_id, &scope_id).await?;
        if !Self::is_complete_scope(pending.expected_tasks, tasks.len()) {
            // 只有清理**确认成功**才允许重建；stop 失败/连接中断时保留 pending 并返回错误。
            self.stop_scope(&scope_id).await.map_err(|e| {
                ServiceError::new(
                    "KERNEL_ERROR",
                    format!("残缺编排清理失败，保留幂等记录待重试: {}", e.message),
                )
            })?;
            return Ok(Recovery::None);
        }
        let status = scope["status"].as_str().unwrap_or("");
        if status == "paused" {
            // 只有「已暂停、授权尚未绑定完、任务还没建」的确定阶段才自动 resume。
            // `tasks_created` 之后 resume 是否执行成功无法从日志区分（可能已成功但响应丢失），
            // 此时遇到 paused 可能来自用户主动暂停，一律保留暂停，不替用户解除。
            let internal_pause = pending.knowledge_ref.is_some()
                && pending.phase.as_deref() == Some("paused_for_grant");
            if internal_pause {
                self.rpc("orchestration/scope/resume", json!({ "scopeId": scope_id }))
                    .await?;
            }
        }
        let mut out = json!({
            "projectId": project_id,
            "workflowId": scope_id,
            "accepted": true,
            "state": "accepted",
            "recovered": true,
            "requestId": pending.request_id,
            "localOnly": pending.local_only,
            "note": "已从内核既有编排恢复幂等回执（未重复创建任务）",
            "tasks": task_receipts(&tasks),
        });
        if let Some(reference) = &pending.knowledge_ref {
            out["knowledgeRef"] = json!(reference);
        }
        if pending.expected_tasks.is_none() {
            out["recoveredWithoutExpectedTasks"] = json!(true);
            out["note"] =
                json!("已从内核既有编排恢复回执，但提交记录缺少期望任务数，任务完整性未经校验");
        }
        Ok(Recovery::Done(out))
    }
}
