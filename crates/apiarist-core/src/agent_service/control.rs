//! 任务取消 / 重试：权限由能力开关统一拒绝，执行前校验任务归属项目。

use super::error::ServiceError;
use super::idempotency::{request_hash, Begin, JournalRecord};
use super::input::{deny_extra, req_request_id, req_str};
use super::inspect;
use super::service::AgentService;
use serde_json::{json, Map, Value};

impl AgentService {
    pub(super) async fn task_control(
        &mut self,
        args: &Map<String, Value>,
    ) -> Result<Value, ServiceError> {
        deny_extra(args, &["requestId", "projectId", "taskId", "action"])?;
        let request_id = req_request_id(args)?;
        let project_id = req_str(args, "projectId")?;
        let task_id = req_str(args, "taskId")?;
        let action = req_str(args, "action")?;
        if !matches!(action.as_str(), "cancel" | "retry") {
            return Err(ServiceError::invalid("action 取值：cancel | retry"));
        }
        self.ensure_project(&project_id)?;
        let caller = self.config.caller_id.trim().to_string();
        let key = format!("control\0{caller}\0{project_id}\0{request_id}");
        let hash = request_hash(&Value::Object(args.clone()));
        let mut record = JournalRecord::new("apiarist_task_control", &project_id, &hash, None);
        record.request_id = Some(request_id.clone());
        record.task_id = Some(task_id.clone());
        record.caller = caller.clone();
        match self.begin_journal(&key, record.clone())? {
            Begin::Done(done) => {
                // 历史回执也必须过一遍当前策略：权限收窄后不能靠重放旧回执继续拿到结果。
                self.recheck_replay_visibility(&project_id, &task_id)
                    .await?;
                return done.response.ok_or_else(missing);
            }
            Begin::Pending(pending) => {
                let current = self.fetch_task(&project_id, &task_id).await?;
                self.ensure_workflow_visible(
                    &project_id,
                    current["scope_id"].as_str().unwrap_or_default(),
                )?;
                let status = current["status"].as_str().unwrap_or("").to_string();
                let epoch = current["epoch"].as_i64().unwrap_or(0);
                let applied = if action == "cancel" {
                    // 「任意终态」不等于「取消成功」：任务可能是自己跑完的。
                    matches!(status.as_str(), "cancelled" | "stopped")
                } else {
                    pending
                        .expected_epoch
                        .is_some_and(|expected| epoch > expected)
                };
                if applied {
                    let response = json!({
                        "taskId": task_id, "action": action, "status": status,
                        "epoch": epoch, "recovered": true,
                    });
                    let mut done = pending;
                    self.journal
                        .complete(&key, &mut done, response.clone())
                        .map_err(|e| ServiceError::new("JOURNAL_ERROR", e.to_string()))?;
                    return Ok(response);
                }
                return self.await_pending(&key, pending).await;
            }
            Begin::Fresh => {}
        }
        let current = match self.fetch_task(&project_id, &task_id).await {
            Ok(task) => task,
            Err(err) => {
                // 未执行前就失败：清掉 pending，避免同键重放进入恢复分支把失败当已执行。
                self.journal.abandon(&key);
                return Err(err);
            }
        };
        let scope_id = current["scope_id"].as_str().unwrap_or_default();
        if let Err(err) = self.ensure_workflow_visible(&project_id, scope_id) {
            self.journal.abandon(&key);
            return Err(err);
        }
        let status = current["status"].as_str().unwrap_or("").to_string();
        // 终态 / 不可重试一律在适配层按状态判定，不依赖内核中文错误文案。
        // 早退前必须放弃 pending：否则同键重放会走恢复分支，把「业务拒绝」当成「已执行」。
        if action == "cancel" && inspect::is_terminal(&status) {
            self.journal.abandon(&key);
            return Err(ServiceError::new("TASK_TERMINAL", "任务已是终态，不能取消"));
        }
        if action == "retry" && !matches!(status.as_str(), "failed" | "cancelled") {
            self.journal.abandon(&key);
            return Err(ServiceError::new(
                "TASK_NOT_RETRYABLE",
                format!("任务当前状态为 {status}，只有 failed / cancelled 可以重试"),
            ));
        }
        if action == "retry" {
            // 重试是一次新的模型调用：提交期要求 localOnly 的编排必须重新预检。
            if let Err(err) = self.ensure_retry_local_only(&project_id, &current).await {
                self.journal.abandon(&key);
                return Err(err);
            }
        }
        record.expected_epoch = Some(current["epoch"].as_i64().unwrap_or(0));
        self.journal
            .save(&key, &mut record)
            .map_err(|e| ServiceError::new("JOURNAL_ERROR", e.to_string()))?;
        let result = if action == "cancel" {
            self.rpc("orchestration/task/cancel", json!({ "taskId": task_id }))
                .await
                .map(|_| {
                    json!({
                        "taskId": task_id, "action": "cancel", "status": "cancelled",
                        "epoch": record.expected_epoch, "recovered": false,
                    })
                })
        } else {
            self.rpc("orchestration/task/retry", json!({ "taskId": task_id }))
                .await
                .map(|res| {
                    let t = &res["task"];
                    json!({
                        "taskId": task_id, "action": "retry",
                        "status": t["status"].as_str().unwrap_or("pending"),
                        "epoch": t["epoch"].as_i64().unwrap_or(0),
                        "recovered": false,
                    })
                })
        };
        match result {
            Ok(response) => {
                self.journal
                    .complete(&key, &mut record, response.clone())
                    .map_err(|e| ServiceError::new("JOURNAL_ERROR", e.to_string()))?;
                Ok(response)
            }
            Err(err) => {
                // 连接层失败（结果未知）：内核可能已经执行，保留 pending 供同键重放复验；
                // 内核明确拒绝（业务错误）才放弃。
                if err.code != "KERNEL_UNAVAILABLE" {
                    self.journal.abandon(&key);
                }
                Err(err)
            }
        }
    }

    /// 重放历史回执时按当前策略复验当前归属；复验本身失败一律返回错误。
    ///
    /// 不能对查询失败「放行」：任务被清理、连接异常或业务错都会把查询变成 Err，
    /// 一律当成通过等于权限收窄后还能靠旧回执继续读取。查询不到任务就返回 NOT_FOUND，
    /// 与 caller 模式下「不可见即不存在」一致（历史读取需要独立可信归属证明，当前不提供）。
    async fn recheck_replay_visibility(
        &mut self,
        project_id: &str,
        task_id: &str,
    ) -> Result<(), ServiceError> {
        if self.config.policy.task_visibility != "caller" {
            return Ok(());
        }
        let current = self.fetch_task(project_id, task_id).await?;
        self.ensure_workflow_visible(project_id, current["scope_id"].as_str().unwrap_or_default())
    }

    /// 提交期要求 localOnly 的编排，重试前必须重新预检：重试是一次新的模型调用，
    /// 期间端点配置可能已经变了。
    ///
    /// 回执缺失 / 读失败 / 解析失败 / 缺字段时不能当成「没有本地约束」（false）：
    /// 那会让原任务的本地约束在重试时凭空消失。约束未知时按「不能证明获准用远端」处理——
    /// 任务当前解析到远端端点就拒绝，要求换新 requestId 重新提交（重新走完整预检）；
    /// 仍解析到本地端点则没有外发风险，放行。
    async fn ensure_retry_local_only(
        &mut self,
        project_id: &str,
        task: &Value,
    ) -> Result<(), ServiceError> {
        let scope_id = task["scope_id"].as_str().unwrap_or_default();
        let receipt = self.journal.workflow_receipt(project_id, scope_id);
        let flag = receipt.as_ref().and_then(|r| r["localOnly"].as_bool());
        let required = self.config.policy.require_local_only || flag.unwrap_or(false);
        if required {
            let (endpoints, roles) = self.load_routing().await?;
            let resolved = Self::resolve_task_model(
                &endpoints,
                &roles,
                task["model"].as_str(),
                task["role"].as_str(),
            )?;
            return Self::ensure_local_only(
                &self.config,
                &endpoints,
                std::slice::from_ref(&resolved),
            );
        }
        if flag.is_some() {
            return Ok(());
        }
        // 约束未知：必须走与提交期**同一份**完整检查——既查任务解析出的模型，也查默认核对
        // 端点（窗口语义核对可能回落到默认端点）。任何一项不是本地都不能证明获准执行。
        let (endpoints, roles) = self.load_routing().await?;
        let resolved = Self::resolve_task_model(
            &endpoints,
            &roles,
            task["model"].as_str(),
            task["role"].as_str(),
        )?;
        Self::ensure_local_only(&self.config, &endpoints, std::slice::from_ref(&resolved))
            .map_err(|_| {
                ServiceError::denied(
                    "原提交记录不可读取，无法证明该任务与默认核对端点均为本地；已拒绝重试，请换新 requestId 重新提交",
                )
            })
    }

    pub(super) async fn fetch_task(
        &mut self,
        project_id: &str,
        task_id: &str,
    ) -> Result<Value, ServiceError> {
        let res = self
            .rpc(
                "orchestration/task/list",
                json!({ "projectId": project_id }),
            )
            .await?;
        res["tasks"]
            .as_array()
            .and_then(|rows| rows.iter().find(|t| t["id"].as_str() == Some(task_id)))
            .cloned()
            .ok_or_else(|| ServiceError::not_found(format!("任务不存在或不属于该项目: {task_id}")))
    }
}

fn missing() -> ServiceError {
    ServiceError::new("JOURNAL_ERROR", "幂等日志缺少响应")
}
