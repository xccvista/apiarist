//! 任务提交：幂等登记、模型解析 / localOnly 预检、受控知识授权与内核编排创建。

use super::error::ServiceError;
use super::idempotency::{request_hash, Begin, JournalRecord};
use super::resolve::ResolvedModel;
use super::service::AgentService;
use super::workflow_grant::GrantContext;
use super::workflow_parse::{parse_submit, SubmitPlan};
use super::workflow_receipt::{
    build_kernel_tasks, missing_response, receipt, scope_id_of, short_tag,
};
use super::workflow_recover::Recovery;
use serde_json::{json, Map, Value};

impl AgentService {
    pub(super) async fn task_submit(
        &mut self,
        args: &Map<String, Value>,
    ) -> Result<Value, ServiceError> {
        let plan = parse_submit(args, &self.config.policy)?;
        if !self.config.policy.allow_explicit_model && plan.tasks.iter().any(|t| t.model.is_some())
        {
            return Err(ServiceError::denied(
                "策略未允许调用方指定具体模型（allowExplicitModel=false）；请改用 role 绑定",
            ));
        }
        self.ensure_project(&plan.project_id)?;
        let caller = self.config.caller_id.trim().to_string();
        let key = format!("submit\0{caller}\0{}\0{}", plan.project_id, plan.request_id);
        let tag = short_tag(&key);
        let hash = request_hash(&Value::Object(args.clone()));
        let mut record = JournalRecord::new(
            "apiarist_task_submit",
            &plan.project_id,
            &hash,
            Some(tag.clone()),
        );
        record.request_id = Some(plan.request_id.clone());
        record.caller = caller.clone();
        record.local_only = plan.local_only;
        record.knowledge_ref = plan.knowledge_ref.clone();
        record.expected_tasks = Some(plan.tasks.len());
        // 整个登记/恢复/执行期间持有该请求键的操作系统独占锁：
        // 原持有者未退出时恢复者拿不到锁，只会等待，不会被「15 秒未刷新」误判为残骸。
        let claim = self.journal.try_claim(&key);
        let _guard = match self.begin_journal(&key, record.clone())? {
            Begin::Done(done) => return done.response.ok_or_else(missing_response),
            Begin::Fresh => match claim {
                Some(guard) => guard,
                // 锁被别人持有但记录还没出现：对方在 claim 与 begin 之间，按进行中处理。
                None => return Err(busy_submit()),
            },
            Begin::Pending(pending) => {
                let Some(guard) = claim else {
                    return self.await_pending(&key, pending).await;
                };
                match self.recover_submit(&key, &tag, &plan.project_id).await? {
                    Recovery::Done(recovered) => {
                        let mut done = pending.clone();
                        self.journal
                            .complete(&key, &mut done, recovered.clone())
                            .map_err(|e| ServiceError::new("JOURNAL_ERROR", e.to_string()))?;
                        return Ok(recovered);
                    }
                    Recovery::InProgress => {
                        drop(guard);
                        return self.await_pending(&key, pending).await;
                    }
                    Recovery::None => {
                        // 内核确认没有对应编排（或残缺已确认停止）：可以安全重来。
                        self.journal.abandon(&key);
                        match self.begin_journal(&key, record.clone())? {
                            Begin::Fresh => guard,
                            Begin::Done(done) => return done.response.ok_or_else(missing_response),
                            Begin::Pending(other) => {
                                drop(guard);
                                return self.await_pending(&key, other).await;
                            }
                        }
                    }
                }
            }
        };
        match self.execute_submit(&plan, &tag, &mut record, &key).await {
            Ok(response) => {
                self.journal
                    .complete(&key, &mut record, response.clone())
                    .map_err(|e| ServiceError::new("JOURNAL_ERROR", e.to_string()))?;
                Ok(response)
            }
            Err(err) => {
                // scopeId 已写入日志的失败保留 pending，同键重放从内核恢复；
                // scope 尚未落日志时，连接层失败（结果未知）或**内核业务错误**（内核可能已建
                // scope 后逐条建任务中途失败，副作用已存在）都保留 pending，由恢复按 tag 找回、
                // 数任务、必要时 stop 后确认清理成功才重来；只有明确的参数/策略拒绝才放弃。
                let side_effects_possible =
                    matches!(err.code, "KERNEL_UNAVAILABLE" | "KERNEL_ERROR");
                if record.scope_id.is_none() && !side_effects_possible {
                    self.journal.abandon(&key);
                }
                Err(err)
            }
        }
    }

    async fn execute_submit(
        &mut self,
        plan: &SubmitPlan,
        tag: &str,
        record: &mut JournalRecord,
        key: &str,
    ) -> Result<Value, ServiceError> {
        let (endpoints, roles) = self.load_routing().await?;
        // 逐任务保存「要写进内核任务的模型」。llm 任务必须写；command/human 任务一旦
        // 解析出显式模型或角色绑定也要写——否则内核会按「角色 → 父会话 → 默认端点」
        // 重新解析，适配层预检认可的模型与实际核对用的模型就不是同一个。
        let mut payload_resolved: Vec<Option<ResolvedModel>> = Vec::with_capacity(plan.tasks.len());
        let mut llm_models: Vec<ResolvedModel> = Vec::new();
        for task in &plan.tasks {
            if task.kind == "llm" {
                let m = Self::resolve_task_model(
                    &endpoints,
                    &roles,
                    task.model.as_deref(),
                    task.role.as_deref(),
                )?;
                llm_models.push(m.clone());
                payload_resolved.push(Some(m));
                continue;
            }
            // 非 llm：只认「确实绑定且能找到」的模型；未知角色或缺失模型由内核继续下探到
            // 默认端点，由 ensure_local_only 对默认端点的校验兜住。
            let bound = match Self::resolve_bound_model(&endpoints, task.model.as_deref())? {
                Some(m) => Some(m),
                None => Self::resolve_bound_role(&endpoints, &roles, task.role.as_deref())?,
            };
            payload_resolved.push(bound);
        }
        if plan.local_only {
            let precheck: Vec<ResolvedModel> = payload_resolved.iter().flatten().cloned().collect();
            Self::ensure_local_only(&self.config, &endpoints, &precheck)?;
        }
        let mut grant_def = None;
        let mut grant_receiver: Option<ResolvedModel> = None;
        if let Some(reference) = &plan.knowledge_ref {
            let def = self.config.grant_def(reference).cloned().ok_or_else(|| {
                ServiceError::denied(format!("未登记的 knowledgeRef: {reference}"))
            })?;
            if def.project_id != plan.project_id {
                return Err(ServiceError::denied("knowledgeRef 不属于当前项目"));
            }
            let first = llm_models.first().cloned().ok_or_else(|| {
                ServiceError::invalid("带 knowledgeRef 的工作流至少需要 1 个 llm 任务")
            })?;
            if llm_models.iter().any(|m| m != &first) {
                return Err(ServiceError::invalid(
                    "带 knowledgeRef 的工作流要求所有 llm 任务解析到同一端点与模型",
                ));
            }
            grant_receiver = Some(first);
            grant_def = Some(def);
        }
        // 准入锁覆盖「活跃数检查 → scope 创建」：同一 journalDir 下的并发提交串行通过，
        // 后到者复查时会看到先到者已创建的 scope，从而遵守 maxOpenWorkflowsPerProject。
        let admission = self.acquire_project_admission(&plan.project_id).await?;
        self.ensure_open_workflow_limit(&plan.project_id).await?;

        let name = format!("{} [ext:{tag}]", plan.title);
        let mut base = json!({
            "projectId": plan.project_id,
            "name": name,
            "mode": plan.mode,
            "joinSemantics": plan.join,
            "maxTasks": plan.tasks.len(),
            "concurrency": plan.concurrency,
            "isolation": plan.isolation,
            "budget": plan.budget,
        });
        if grant_def.is_none() {
            base["tasks"] = Value::Array(build_kernel_tasks(&plan.tasks, &payload_resolved));
            let created = self.rpc("orchestration/scope/create", base).await?;
            let scope_id = scope_id_of(&created)?;
            self.journal_save_scope(record, key, &scope_id)?;
            drop(admission);
            let tasks = self.list_scope_tasks(&plan.project_id, &scope_id).await?;
            ensure_task_count(plan, &tasks)?;
            return Ok(receipt(plan, &scope_id, &tasks));
        }

        // 受控知识授权路径：先建空 scope → 暂停 → 设置 scope 级授权 → 逐条建任务 → 恢复。
        let created = self.rpc("orchestration/scope/create", base).await?;
        let scope_id = scope_id_of(&created)?;
        if let Err(e) = self.journal_save_scope(record, key, &scope_id) {
            self.cleanup_scope(&scope_id).await;
            return Err(e);
        }
        drop(admission);
        let result = self
            .bind_grant_and_create_tasks(
                plan,
                &scope_id,
                GrantContext {
                    receiver: grant_receiver.as_ref(),
                    def: grant_def.as_ref(),
                },
                key,
                record,
            )
            .await;
        if let Err(err) = result {
            // 只有 stop 确认成功才清掉日志里的 scopeId 并允许按「确定失败」放弃 pending；
            // 清理失败时保留 scopeId，同键重放会找到残缺 scope 再试清理，绝不在旧 scope
            // 可能仍存活时再建一个。
            if self.stop_scope(&scope_id).await.is_ok() {
                record.scope_id = None;
                self.journal
                    .save(key, record)
                    .map_err(|e| ServiceError::new("JOURNAL_ERROR", e.to_string()))?;
            } else {
                self.cleanup_scope(&scope_id).await;
            }
            return Err(err);
        }
        let tasks = self.list_scope_tasks(&plan.project_id, &scope_id).await?;
        ensure_task_count(plan, &tasks)?;
        Ok(receipt(plan, &scope_id, &tasks))
    }
}

fn ensure_task_count(plan: &SubmitPlan, tasks: &[Value]) -> Result<(), ServiceError> {
    if AgentService::is_complete_scope(Some(plan.tasks.len()), tasks.len()) {
        return Ok(());
    }
    Err(ServiceError::new(
        "KERNEL_ERROR",
        format!(
            "内核编排任务数 {} 与提交期望 {} 不一致，未按完整受理返回；同键重放将按恢复流程处理",
            tasks.len(),
            plan.tasks.len()
        ),
    ))
}

fn busy_submit() -> ServiceError {
    ServiceError::new(
        "IDEMPOTENCY_IN_PROGRESS",
        "同一 requestId 的请求仍在处理中，请稍后用相同 requestId 重试",
    )
    .retryable(true)
}
