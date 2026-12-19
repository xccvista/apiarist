//! 受控知识授权路径：空 scope 已建好后暂停、绑定 scope 级授权、逐条建任务、恢复。

use super::config::KnowledgeGrantDef;
use super::error::ServiceError;
use super::idempotency::JournalRecord;
use super::resolve::ResolvedModel;
use super::service::AgentService;
use super::workflow_parse::SubmitPlan;
use serde_json::json;

impl AgentService {
    pub(super) async fn bind_grant_and_create_tasks(
        &mut self,
        plan: &SubmitPlan,
        scope_id: &str,
        ctx: GrantContext<'_>,
        key: &str,
        record: &mut JournalRecord,
    ) -> Result<(), ServiceError> {
        let GrantContext { receiver, def } = ctx;
        let (Some(receiver), Some(def)) = (receiver, def) else {
            return Err(ServiceError::invalid("内部错误：缺少知识授权上下文"));
        };
        // 每推进一步就刷新一次 pending 记录的 updated_at：知识路径连续多次 RPC 可能超过
        // 陈旧期，不刷新会被并发的恢复请求误判为「持有者已消失」而停掉正在建造的编排。
        record.phase = Some("paused_for_grant".to_string());
        self.refresh_journal(key, record)?;
        self.rpc("orchestration/scope/pause", json!({ "scopeId": scope_id }))
            .await?;
        self.refresh_journal(key, record)?;
        let wrapper = self
            .fetch_current_catalog(&plan.project_id, &def.spec_id)
            .await?;
        self.refresh_journal(key, record)?;
        let grant = Self::build_scope_grant(def, &wrapper)?;
        let got = self
            .rpc(
                "knowledge/scope/get",
                json!({
                    "projectId": plan.project_id,
                    "scopeId": scope_id,
                    "endpointId": receiver.endpoint_id,
                    "model": receiver.model,
                }),
            )
            .await
            .map_err(|e| knowledge_error(e, "读取接收端指纹失败"))?;
        self.refresh_journal(key, record)?;
        let revision = got["revision"].as_i64().unwrap_or(0);
        let receiver_fp = got["receiver"]
            .as_str()
            .ok_or_else(|| ServiceError::new("KNOWLEDGE_UNAVAILABLE", "内核未返回接收端指纹"))?;
        self.rpc(
            "knowledge/scope/set",
            json!({
                "projectId": plan.project_id,
                "scopeId": scope_id,
                "baseline": revision,
                "receiver": receiver_fp,
                "endpointId": receiver.endpoint_id,
                "model": receiver.model,
                "grant": grant,
                "taskSentences": {},
            }),
        )
        .await
        .map_err(|e| knowledge_error(e, "建立编排知识授权失败"))?;
        self.refresh_journal(key, record)?;
        for task in &plan.tasks {
            let mut params = json!({
                "scopeId": scope_id,
                "title": task.title,
                "kind": task.kind,
                "model": receiver.model,
            });
            if let Some(d) = &task.description {
                params["description"] = json!(d);
            }
            if let Some(r) = &task.role {
                params["role"] = json!(r);
            }
            if let Some(c) = &task.command {
                params["command"] = json!(c);
            }
            self.rpc("orchestration/task/create", params).await?;
            self.refresh_journal(key, record)?;
        }
        record.phase = Some("tasks_created".to_string());
        self.refresh_journal(key, record)?;
        self.rpc("orchestration/scope/resume", json!({ "scopeId": scope_id }))
            .await?;
        record.phase = Some("running".to_string());
        self.refresh_journal(key, record)?;
        Ok(())
    }

    /// 刷新 pending 记录的更新时间（不改变状态与响应）。
    fn refresh_journal(&self, key: &str, record: &mut JournalRecord) -> Result<(), ServiceError> {
        self.journal
            .save(key, record)
            .map_err(|e| ServiceError::new("JOURNAL_ERROR", e.to_string()))
    }
}

/// 保留连接层错误的原始码与 retryable 语义（结果未知不能被改写成普通业务错误）；
/// 内核明确业务错误才归为 `KNOWLEDGE_UNAVAILABLE`。
fn knowledge_error(err: ServiceError, context: &str) -> ServiceError {
    if err.code == "KERNEL_UNAVAILABLE" {
        return err;
    }
    ServiceError::new(
        "KNOWLEDGE_UNAVAILABLE",
        format!("{context}: {}", err.message),
    )
}

/// 知识授权路径的接收端与授权定义（具名组合，避免继续拉长位置参数）。
pub(super) struct GrantContext<'a> {
    pub receiver: Option<&'a ResolvedModel>,
    pub def: Option<&'a KnowledgeGrantDef>,
}
