//! 编排 scope 辅助：活跃上限、任务列表、半成品清理与日志回写。

use super::error::ServiceError;
use super::idempotency::JournalRecord;
use super::idempotency_claim::ClaimGuard;
use super::service::AgentService;
use crate::logging::LogErr;
use serde_json::{json, Value};
use std::time::Duration;

impl AgentService {
    /// 项目级准入锁：把「查活跃数 → 建 scope」包进同一把操作系统独占锁，让本机同一用户的
    /// 多个服务实例/进程（即使 `journalDir` 不同）串行经历预检与创建，避免并发提交同时看到
    /// 名额未满而突破 `maxOpenWorkflowsPerProject`。跨机器/不同 OS 用户仍无协调（内核无事务预留）。
    pub(super) async fn acquire_project_admission(
        &self,
        project_id: &str,
    ) -> Result<ClaimGuard, ServiceError> {
        let key = format!("admission\0{project_id}");
        for _ in 0..100 {
            if let Some(guard) = super::idempotency_claim::try_claim_global(&key) {
                return Ok(guard);
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        Err(
            ServiceError::conflict("该项目正有其它工作流在创建，请稍后用新的 requestId 重试")
                .retryable(true),
        )
    }
    /// 活跃（running/paused）编排数不得超过策略上限，防止外部调用方无限堆积任务。
    pub(super) async fn ensure_open_workflow_limit(
        &mut self,
        project_id: &str,
    ) -> Result<(), ServiceError> {
        let limit = self.config.policy.max_open_workflows_per_project;
        let res = self
            .rpc(
                "orchestration/scope/list",
                json!({ "projectId": project_id, "includeDeleted": false }),
            )
            .await?;
        let open = res["scopes"]
            .as_array()
            .map(|rows| {
                rows.iter()
                    .filter(|s| matches!(s["status"].as_str(), Some("running" | "paused")))
                    .count()
            })
            .unwrap_or(0);
        if open >= limit {
            return Err(ServiceError::conflict(format!(
                "项目活跃编排数已达策略上限 {limit}，请等待现有工作流结束后再提交"
            )));
        }
        Ok(())
    }

    pub(super) async fn list_scope_tasks(
        &mut self,
        project_id: &str,
        scope_id: &str,
    ) -> Result<Vec<Value>, ServiceError> {
        let res = self
            .rpc(
                "orchestration/task/list",
                json!({ "projectId": project_id, "scopeId": scope_id }),
            )
            .await?;
        Ok(res["tasks"].as_array().cloned().unwrap_or_default())
    }

    /// 停止指定 scope；恢复路径必须据此判断清理是否成功，不能把失败当已清理。
    pub(super) async fn stop_scope(&mut self, scope_id: &str) -> Result<(), ServiceError> {
        self.rpc("orchestration/scope/stop", json!({ "scopeId": scope_id }))
            .await
            .map(|_| ())
    }

    /// 尽力把半成品 scope 停掉；调用方已经持有原始错误，这里不再覆盖错误语义。
    pub(super) async fn cleanup_scope(&mut self, scope_id: &str) {
        self.stop_scope(scope_id)
            .await
            .ignore_with_log("清理半成品编排失败");
    }

    pub(super) fn journal_save_scope(
        &self,
        record: &mut JournalRecord,
        key: &str,
        scope_id: &str,
    ) -> Result<(), ServiceError> {
        record.scope_id = Some(scope_id.to_string());
        self.journal
            .save(key, record)
            .map_err(|e| ServiceError::new("JOURNAL_ERROR", e.to_string()))
    }
}
