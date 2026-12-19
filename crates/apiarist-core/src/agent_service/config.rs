//! 对外服务策略配置（仓库外的受信文件）。

use anyhow::{anyhow, ensure, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

/// 策略配置根。未知字段一律拒绝，避免拼写错误静默放宽权限。
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServiceConfig {
    #[serde(default = "default_version")]
    pub version: u32,
    /// 外部调用者身份：由本地配置固化，绝不从工具参数读取。
    pub caller_id: String,
    #[serde(default)]
    pub policy: PolicyConfig,
    #[serde(default)]
    pub models: ModelsConfig,
    #[serde(default)]
    pub knowledge: KnowledgeConfig,
    /// 幂等日志目录；省略时使用 `<data_dir>/agent-service`。
    pub journal_dir: Option<PathBuf>,
}

fn default_version() -> u32 {
    1
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PolicyConfig {
    pub allowed_projects: Vec<String>,
    pub allow_task_submit: bool,
    pub allow_task_control: bool,
    pub allow_commands: bool,
    pub allow_human_tasks: bool,
    pub allow_explicit_model: bool,
    pub allow_knowledge_query: bool,
    pub allow_knowledge_propose: bool,
    pub allow_worktree_isolation: bool,
    pub require_local_only: bool,
    pub max_tasks_per_workflow: usize,
    pub max_concurrency: usize,
    pub max_open_workflows_per_project: usize,
    pub max_event_wait_seconds: u64,
    pub max_result_bytes: usize,
    pub max_propose_bytes: usize,
    /// 任务可见范围：`project`（默认，同项目全部可见）| `caller`（只看本 callerId 提交的编排）。
    /// 同一个 `callerId` 只对应一份策略文件，因此 `caller` 等价于「只看本服务实例创建的编排」。
    pub task_visibility: String,
}

impl Default for PolicyConfig {
    fn default() -> Self {
        Self {
            allowed_projects: Vec::new(),
            allow_task_submit: false,
            allow_task_control: false,
            allow_commands: false,
            allow_human_tasks: false,
            allow_explicit_model: false,
            allow_knowledge_query: false,
            allow_knowledge_propose: false,
            allow_worktree_isolation: false,
            require_local_only: false,
            max_tasks_per_workflow: 3,
            max_concurrency: 2,
            max_open_workflows_per_project: 4,
            max_event_wait_seconds: 30,
            max_result_bytes: 200_000,
            max_propose_bytes: 16_384,
            task_visibility: "project".to_string(),
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ModelsConfig {
    /// 操作员显式判定为本地的端点 id；未列入的端点一律按远端对待。
    pub local_endpoints: Vec<String>,
    /// 允许外部看到的端点 id；空 = 不额外过滤（仍受 localEndpoints 标注约束）。
    /// 填入后，未列出的端点及其模型名不会出现在 `apiarist_models` 里。
    pub visible_endpoints: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct KnowledgeConfig {
    pub max_bytes: usize,
    /// 外部可查询的知识投影范围：仅这些节点的已发布句子可见。
    pub external_specs: Vec<ExternalSpec>,
    /// 可供外部任务引用的受控知识授权定义。
    pub grants: Vec<KnowledgeGrantDef>,
}

impl Default for KnowledgeConfig {
    fn default() -> Self {
        Self {
            max_bytes: 32_000,
            external_specs: Vec::new(),
            grants: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExternalSpec {
    pub project_id: String,
    pub spec_id: String,
    pub nodes: Vec<String>,
}

impl ExternalSpec {
    pub fn allows_node(&self, node: &str) -> bool {
        self.nodes.iter().any(|n| n == node)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct KnowledgeGrantDef {
    #[serde(rename = "ref")]
    pub reference: String,
    pub project_id: String,
    pub spec_id: String,
    pub primary: String,
    #[serde(default)]
    pub references: Vec<String>,
    #[serde(default = "default_grant_budget")]
    pub budget_bytes: usize,
}

fn default_grant_budget() -> usize {
    8_000
}

impl ServiceConfig {
    /// 从仓库外的 TOML 文件读取并校验策略。
    pub fn load(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path).map_err(|e| {
            anyhow!(
                "无法读取外部 Agent 服务策略文件 {}: {e}（可用 --config 或 APIARIST_AGENT_SERVICE_CONFIG 指定）",
                path.display()
            )
        })?;
        let cfg: Self = toml::from_str(&raw)
            .map_err(|e| anyhow!("策略文件 {} 解析失败: {e}", path.display()))?;
        cfg.validate()?;
        Ok(cfg)
    }

    pub fn validate(&self) -> Result<()> {
        ensure!(self.version == 1, "策略文件 version 仅支持 1");
        let caller = self.caller_id.trim();
        ensure!(!caller.is_empty(), "策略文件缺少 callerId");
        ensure!(caller.len() <= 64, "callerId 过长（最多 64 字符）");
        ensure!(
            !caller.chars().any(char::is_control),
            "callerId 不能包含控制字符"
        );
        let p = &self.policy;
        ensure!(
            (1..=5).contains(&p.max_tasks_per_workflow),
            "policy.maxTasksPerWorkflow 取值 1–5"
        );
        ensure!(
            (1..=5).contains(&p.max_concurrency),
            "policy.maxConcurrency 取值 1–5"
        );
        ensure!(
            (1..=100).contains(&p.max_open_workflows_per_project),
            "policy.maxOpenWorkflowsPerProject 取值 1–100"
        );
        ensure!(
            p.max_event_wait_seconds <= 60,
            "policy.maxEventWaitSeconds 取值 0–60"
        );
        ensure!(
            (4_096..=4_000_000).contains(&p.max_result_bytes),
            "policy.maxResultBytes 取值 4096–4000000"
        );
        ensure!(
            (256..=262_144).contains(&p.max_propose_bytes),
            "policy.maxProposeBytes 取值 256–262144"
        );
        ensure!(
            matches!(p.task_visibility.as_str(), "project" | "caller"),
            "policy.taskVisibility 只支持 project / caller"
        );
        ensure!(
            (256..=1_000_000).contains(&self.knowledge.max_bytes),
            "knowledge.maxBytes 取值 256–1000000"
        );
        for spec in &self.knowledge.external_specs {
            ensure!(
                !spec.project_id.trim().is_empty()
                    && !spec.spec_id.trim().is_empty()
                    && !spec.nodes.is_empty(),
                "knowledge.externalSpecs 每项需要 projectId、specId 与非空 nodes"
            );
            ensure!(
                spec.nodes.iter().all(|n| !n.trim().is_empty()),
                "knowledge.externalSpecs.nodes 不能含空节点"
            );
        }
        let mut seen = Vec::new();
        for g in &self.knowledge.grants {
            ensure!(
                !g.reference.trim().is_empty()
                    && !g.project_id.trim().is_empty()
                    && !g.spec_id.trim().is_empty()
                    && !g.primary.trim().is_empty(),
                "knowledge.grants 每项需要 ref、projectId、specId 与 primary"
            );
            ensure!(
                g.references.iter().all(|r| r != &g.primary),
                "knowledge.grants.references 不能包含 primary 自身"
            );
            ensure!(
                (256..=1_000_000).contains(&g.budget_bytes),
                "knowledge.grants.budgetBytes 取值 256–1000000"
            );
            ensure!(
                !seen.contains(&g.reference),
                "knowledge.grants 的 ref 重复: {}",
                g.reference
            );
            seen.push(g.reference.clone());
        }
        Ok(())
    }

    pub fn project_allowed(&self, project_id: &str) -> bool {
        self.policy.allowed_projects.iter().any(|p| p == project_id)
    }

    pub fn endpoint_is_local(&self, endpoint_id: &str) -> bool {
        self.models
            .local_endpoints
            .iter()
            .any(|id| id == endpoint_id)
    }

    pub fn external_spec(&self, project_id: &str, spec_id: &str) -> Option<&ExternalSpec> {
        self.knowledge
            .external_specs
            .iter()
            .find(|s| s.project_id == project_id && s.spec_id == spec_id)
    }

    pub fn grant_def(&self, reference: &str) -> Option<&KnowledgeGrantDef> {
        self.knowledge
            .grants
            .iter()
            .find(|g| g.reference == reference)
    }

    pub fn knowledge_propose_specs(&self, project_id: &str) -> Vec<&str> {
        let mut ids: Vec<&str> = self
            .knowledge
            .external_specs
            .iter()
            .filter(|s| s.project_id == project_id)
            .map(|s| s.spec_id.as_str())
            .collect();
        for g in &self.knowledge.grants {
            if g.project_id == project_id && !ids.contains(&g.spec_id.as_str()) {
                ids.push(g.spec_id.as_str());
            }
        }
        ids
    }
}
