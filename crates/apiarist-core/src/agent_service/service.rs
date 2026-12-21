//! `AgentService`：协议无关的对外工具实现，复用内核 loopback JSON-RPC。

use super::config::ServiceConfig;
use super::error::{success_envelope, ServiceError};
use super::idempotency::Journal;
use super::input::as_object;
use super::schemas::{spec_by_name, Capability, ToolSpec};
use crate::client::Client;
use serde_json::{json, Value};

pub struct AgentService {
    pub(super) config: ServiceConfig,
    pub(super) client: Client,
    pub(super) journal: Journal,
}

impl AgentService {
    /// 使用已建立的客户端构造服务；幂等日志落 `<journalDir|data_dir/agent-service>`。
    pub fn new(config: ServiceConfig, client: Client) -> Result<Self, ServiceError> {
        config
            .validate()
            .map_err(|e| ServiceError::new("SERVICE_INIT", e.to_string()))?;
        let dir = config
            .journal_dir
            .clone()
            .unwrap_or_else(|| crate::paths::data_dir().join("agent-service"));
        let journal = Journal::new(dir)
            .map_err(|e| ServiceError::new("SERVICE_INIT", format!("无法打开幂等日志目录: {e}")))?;
        Ok(Self {
            config,
            client,
            journal,
        })
    }

    /// 连接运行中的内核并构造服务。
    pub async fn connect(config: ServiceConfig) -> Result<Self, ServiceError> {
        let client = Client::connect().await.map_err(ServiceError::from_kernel)?;
        Self::new(config, client)
    }

    /// 供测试与嵌入方使用：直接连接指定端口的本机内核。
    pub async fn connect_endpoint(
        config: ServiceConfig,
        port: u16,
        token: &str,
    ) -> Result<Self, ServiceError> {
        let client = Client::connect_endpoint(port, token)
            .await
            .map_err(ServiceError::from_kernel)?;
        Self::new(config, client)
    }

    pub fn config(&self) -> &ServiceConfig {
        &self.config
    }

    /// 当前策略下对调用方可见的工具（未开启能力的工具不暴露）。
    pub fn enabled_tools(&self) -> Vec<ToolSpec> {
        super::schemas::enabled_tool_specs(&self.config)
    }

    pub(super) fn capability_enabled(&self, capability: Capability) -> bool {
        super::schemas::capability_enabled(&self.config, capability)
    }

    /// 统一工具调用入口：返回稳定信封 `{ok:true,result}` / `{ok:false,error}`。
    pub async fn call_tool_json(&mut self, tool: &str, args: Value) -> Value {
        match self.dispatch(tool, args).await {
            Ok(result) => success_envelope(result),
            Err(err) => err.error_envelope(),
        }
    }

    /// 工具分发：先校验工具存在与能力开关，再校验入参对象。
    pub async fn dispatch(&mut self, tool: &str, args: Value) -> Result<Value, ServiceError> {
        let Some(spec) = spec_by_name(tool) else {
            return Err(ServiceError::not_found(format!("未知工具: {tool}")));
        };
        if !self.capability_enabled(spec.capability) {
            return Err(ServiceError::denied(format!(
                "工具 {tool} 未对当前外部调用者开启"
            )));
        }
        let object = as_object(&args)?;
        match tool {
            "apiarist_capabilities" => {
                super::input::deny_extra(object, &[])?;
                Ok(self.capabilities())
            }
            "apiarist_project_list" => {
                super::input::deny_extra(object, &[])?;
                self.project_list().await
            }
            "apiarist_models" => {
                super::input::deny_extra(object, &["sinceRevision"])?;
                let since = super::input::opt_i64(object, "sinceRevision")?;
                if since.is_some_and(|v| v < 0) {
                    return Err(ServiceError::invalid("sinceRevision 必须 ≥ 0"));
                }
                self.models(since).await
            }
            "apiarist_task_submit" => self.task_submit(object).await,
            "apiarist_task_status" => self.task_status(object).await,
            "apiarist_task_result" => self.task_result(object).await,
            "apiarist_events" => self.events(object).await,
            "apiarist_task_control" => self.task_control(object).await,
            "apiarist_knowledge_query" => self.knowledge_query(object).await,
            "apiarist_knowledge_propose" => self.knowledge_propose(object).await,
            other => Err(ServiceError::not_found(format!("未知工具: {other}"))),
        }
    }

    /// `policy.taskVisibility = caller` 时，只允许访问本调用方提交过的编排。
    /// 默认 `project`：同项目内可见，行为与既有部署一致。
    pub(super) fn ensure_workflow_visible(
        &self,
        project_id: &str,
        workflow_id: &str,
    ) -> Result<(), ServiceError> {
        if self.config.policy.task_visibility != "caller" {
            return Ok(());
        }
        if self
            .journal
            .owns_workflow(self.config.caller_id.trim(), project_id, workflow_id)
        {
            return Ok(());
        }
        Err(ServiceError::not_found(format!(
            "工作流不存在或未向本调用方开放: {workflow_id}"
        )))
    }

    /// 写操作（取消 / 重试）必须验证编排归属：只有提交该编排的调用方才可以操作。
    /// `caller` 可见性下与「不存在」一致返回 NOT_FOUND；`project` 共享可见性下返回 POLICY_DENIED。
    pub(super) fn ensure_workflow_owned(
        &self,
        project_id: &str,
        workflow_id: &str,
    ) -> Result<(), ServiceError> {
        if self
            .journal
            .owns_workflow(self.config.caller_id.trim(), project_id, workflow_id)
        {
            return Ok(());
        }
        if self.config.policy.task_visibility == "caller" {
            return Err(ServiceError::not_found(format!(
                "工作流不存在或未向本调用方开放: {workflow_id}"
            )));
        }
        Err(ServiceError::denied(format!(
            "该编排由其他调用方提交，当前调用方不能取消或重试: {workflow_id}"
        )))
    }

    /// 内核 RPC 包装：连接错误归类为可重试的 `KERNEL_UNAVAILABLE`。
    pub(super) async fn rpc(&mut self, method: &str, params: Value) -> Result<Value, ServiceError> {
        self.client
            .call(method, params, |_| {})
            .await
            .map_err(ServiceError::from_kernel)
    }

    /// 项目白名单校验：空名单即全部拒绝。
    pub(super) fn ensure_project(&self, project_id: &str) -> Result<(), ServiceError> {
        if self.config.project_allowed(project_id) {
            Ok(())
        } else {
            Err(ServiceError::project_denied(project_id))
        }
    }

    fn capabilities(&self) -> Value {
        let policy = &self.config.policy;
        let tool_names: Vec<&str> = self.enabled_tools().iter().map(|t| t.name).collect();
        let refs: Vec<&str> = self
            .config
            .knowledge
            .grants
            .iter()
            .map(|g| g.reference.as_str())
            .collect();
        json!({
            "callerId": self.config.caller_id.trim(),
            "service": "apiarist-agent-service",
            "serviceVersion": env!("CARGO_PKG_VERSION"),
            "policy": {
                "allowedProjects": policy.allowed_projects,
                "taskVisibility": policy.task_visibility,
                "capabilities": {
                    "read": true,
                    "taskSubmit": policy.allow_task_submit,
                    "taskControl": policy.allow_task_control,
                    "commands": policy.allow_commands,
                    "humanTasks": policy.allow_human_tasks,
                    "knowledgeQuery": policy.allow_knowledge_query,
                    "knowledgePropose": policy.allow_knowledge_propose,
                    "worktreeIsolation": policy.allow_worktree_isolation,
                    "localOnlyRequired": policy.require_local_only,
                    "explicitModel": policy.allow_explicit_model,
                },
                "limits": {
                    "maxTasksPerWorkflow": policy.max_tasks_per_workflow,
                    "maxConcurrency": policy.max_concurrency,
                    "maxOpenWorkflowsPerProject": policy.max_open_workflows_per_project,
                    "maxEventWaitSeconds": policy.max_event_wait_seconds,
                    "maxResultBytes": policy.max_result_bytes,
                    "maxProposeBytes": policy.max_propose_bytes,
                }
            },
            "taskKinds": ["llm", "command", "human"],
            "tools": tool_names,
            "knowledgeRefs": refs,
            "notes": [
                "调用身份 callerId 由本地受信配置固化，不从工具参数读取",
                "受理回执不等于完成；请用任务状态/结果与事件游标确认",
                "知识授权只能引用本地登记的 knowledgeRefs，外部调用者不能自行扩大授权"
            ]
        })
    }
}
