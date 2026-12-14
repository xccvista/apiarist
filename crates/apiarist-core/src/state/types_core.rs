use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct ProjectRow {
    pub id: String,
    pub name: String,
    pub root_dir: Option<String>,
    pub status: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub session_count: i64,
    pub open_scopes: i64,
    /// 绑定的行业包 id；None = 未绑定（基础包语义）。
    pub industry: Option<String>,
    /// 绑定时固定的行业包修订。
    pub industry_rev: Option<i64>,
    pub asset_count: i64,
    pub spec_count: i64,
}

/// 行业包注册表条目（需求 §8.3）。
#[derive(Debug, Clone, Serialize)]
pub struct IndustryPackRow {
    pub id: String,
    pub name: String,
    pub version: String,
    pub industry: Option<String>,
    pub summary: Option<String>,
    pub rev: i64,
    pub digest: String,
    pub deleted: bool,
    /// 待发布草稿的 rev；None = 无草稿。
    pub draft_rev: Option<i64>,
    /// 绑定该包的项目数。
    pub project_count: i64,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 已发布修订（不可变）。
#[derive(Debug, Clone, Serialize)]
pub struct PackRevisionRow {
    pub id: String,
    pub pack_id: String,
    pub rev: i64,
    pub data: serde_json::Value,
    pub digest: String,
    pub note: Option<String>,
    pub author: String,
    pub published_at: i64,
}

/// 草稿修订（可反复编辑，发布后删除）。
#[derive(Debug, Clone, Serialize)]
pub struct PackDraftRow {
    pub pack_id: String,
    pub base_rev: i64,
    pub rev: i64,
    pub data: serde_json::Value,
    pub digest: String,
    pub changes: serde_json::Value,
    pub author: String,
    pub note: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 治理收件箱条目（需求 §11.1）。
#[derive(Debug, Clone, Serialize)]
pub struct InboxItemRow {
    pub id: String,
    pub project_id: String,
    pub session_id: Option<String>,
    pub kind: String,
    pub title: String,
    pub reason: Option<String>,
    pub risk: String,
    pub state: String,
    pub payload: serde_json::Value,
    pub source: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub decided_at: Option<i64>,
    pub decided_by: Option<String>,
}

/// 审计查询行（字段与 `audit_events` 一一对应，导出保留原始字段）。
#[derive(Debug, Clone, Serialize)]
pub struct AuditRow {
    pub id: String,
    pub at: i64,
    pub session_id: Option<String>,
    pub action: String,
    pub path: Option<String>,
    pub approval: Option<String>,
    pub hash_before: Option<String>,
    pub hash_after: Option<String>,
    pub detail: serde_json::Value,
}

/// 审计过滤条件（动作按前缀匹配，例如 `asset` 命中 `asset.delete`）。
#[derive(Debug, Clone, Default)]
pub struct AuditFilter<'a> {
    pub session_id: Option<&'a str>,
    pub action: Option<&'a str>,
    pub query: Option<&'a str>,
    pub limit: i64,
    pub offset: i64,
}

/// 能力账本条目（发现阶段字段；完整体单独读取）。
#[derive(Debug, Clone, Serialize)]
pub struct CapabilityRow {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub version: Option<String>,
    pub description: Option<String>,
    pub scope: String,
    pub project_id: Option<String>,
    pub path: Option<String>,
    pub triggers: Vec<String>,
    pub enabled: bool,
    pub status: String,
    pub source: String,
    pub activation_count: i64,
    pub last_activated_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 定时作业（归属项目；`pack_rev` 是创建时固定的行业包修订）。
#[derive(Debug, Clone, Serialize)]
pub struct ScheduleRow {
    pub id: String,
    pub project_id: String,
    pub pack_rev: String,
    pub flow: String,
    pub name: String,
    pub cron: String,
    pub output: Option<String>,
    pub enabled: bool,
    pub next_run_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
    /// 派生字段：项目当前绑定的行业包 id（未绑定为 None），用于展示与编辑校验。
    pub pack_id: Option<String>,
    /// 唤醒收件人（v25 `notify_session`，台账 D9b）：建规则的会话，创建时固化、编辑不变；
    /// 定时触发拉起的 scope 继承该值，收敛时作为 wake_outbox 投递目标；
    /// None = 无收件人 → 收件箱 + warn，不静默丢弃。
    pub notify_session: Option<String>,
}

/// 编排：一次目标拆分（15 §3.1）。
#[derive(Debug, Clone, Serialize)]
pub struct ScopeRow {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub mode: String,
    pub join_semantics: String,
    pub status: String,
    pub max_tasks: i64,
    pub concurrency: i64,
    pub budget: serde_json::Value,
    pub source: String,
    pub created_at: i64,
    pub updated_at: i64,
    pub task_total: i64,
    pub task_terminal: i64,
    pub task_running: i64,
    pub control_mode: String,
    /// 收敛唤醒收件人（v24 `notify_session`，台账 D9）：收敛时同事务落 wake_outbox 的
    /// 目标会话；None = 无收件人 → 收件箱 + warn，不静默丢弃。路由只看本字段，与 source 无关。
    pub notify_session: Option<String>,
    /// 工作区隔离方式（v27，ADR 0019 §3 遗留项）：`none` = worker 只写自己的交付目录；
    /// `worktree`（取值常量见 [`crate::worktree::ISOLATION_WORKTREE`]）= 每个子任务
    /// 执行前开一个 git worktree 并把工作目录绑进去。
    pub isolation: String,
}

/// 编排：子任务（15 §3.2）。
#[derive(Debug, Clone, Serialize)]
pub struct TaskRow {
    pub id: String,
    pub scope_id: String,
    pub project_id: String,
    pub epoch: i64,
    pub title: String,
    /// 任务正文（v26）：执行与语义核对共用的「任务定义」。None / 空 = 回退用标题。
    pub description: Option<String>,
    pub model: Option<String>,
    /// 角色绑定键（v24 `role`，台账 D5）：worker 据此查 `orch.roleBindings`
    /// 解析模型与角色 prompt；None = 未绑定角色。
    pub role: Option<String>,
    /// 执行方式（v23）："llm"=模型补全，"command"=跑 shell 命令 / 工具。
    pub kind: String,
    /// command 子任务的命令文本；llm 子任务为 None。
    pub command: Option<String>,
    /// human 决策节点的问题与分支模板（v24 `ask_json`，台账 D7）；llm / command 为 None。
    pub ask: Option<serde_json::Value>,
    pub status: String,
    pub lease_until: Option<i64>,
    pub budget_remaining_ms: Option<i64>,
    pub watchdog: String,
    pub claim: Option<serde_json::Value>,
    pub evidence: Option<serde_json::Value>,
    pub verdict: Option<String>,
    pub artifacts: Option<serde_json::Value>,
    pub parent_session_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 变更账本行：一次单文件文本变更（正文按 256KB 截断后入库）。
#[derive(Debug, Clone, Serialize)]
pub struct ChangeSetRow {
    pub id: String,
    pub project_id: Option<String>,
    pub session_id: String,
    pub task_id: Option<String>,
    pub path: String,
    pub dir: String,
    pub kind: String,
    pub hash_before: Option<String>,
    pub hash_after: Option<String>,
    pub additions: i64,
    pub deletions: i64,
    pub bytes: i64,
    pub truncated: bool,
    pub created_at: i64,
    pub before_text: Option<String>,
    pub after_text: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskEventRow {
    pub seq: i64,
    pub project_id: String,
    pub scope_id: Option<String>,
    pub task_id: Option<String>,
    #[serde(rename = "type")]
    pub kind: String,
    pub category: String,
    pub message: String,
    pub payload: Option<serde_json::Value>,
    pub at: i64,
}

/// 事件分类（15 §7.1）。
pub const EVENT_CATEGORIES: &[&str] = &["terminal", "control", "suspect", "fence", "scheduler"];

/// 资产账本行（v9）。`path` 是原始位置；删除后文件在回收区，账本仍指向原路径。
#[derive(Debug, Clone, Serialize)]
pub struct AssetRow {
    pub id: String,
    pub project_id: String,
    pub session_id: Option<String>,
    pub name: String,
    pub path: String,
    pub kind: String,
    pub state: String,
    pub purpose: Option<String>,
    pub size: i64,
    pub content_hash: Option<String>,
    pub ref_count: i64,
    pub origin: String,
    pub restorable: bool,
    pub archived_at: Option<i64>,
    pub deleted_at: Option<i64>,
    pub purge_at: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}
