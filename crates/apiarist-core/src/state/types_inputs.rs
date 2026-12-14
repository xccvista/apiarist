//! 写入侧入参结构体：字段与对应表列 1:1 映射。
//!
//! 为什么要有这一层：`Store` 的创建/落库方法普遍 7–11 个参数，位置传参既触发
//! `clippy::too_many_arguments`，也让调用点出现「kind 与 category 填反」这类
//! 编译期抓不住的错误（`append_task_event` 尤甚）。改成具名字段后：
//! - 调用点自解释，字段顺序无关；
//! - 参数集合与表列一一对应，加列时只需扩结构体，不再改动每个调用点的位置；
//! - 全部字段是共享引用，结构体 `Copy`，转发（如 `orchestrator::emit`）零成本。
//!
//! 约定：只用于「一次写入的完整描述」；单列更新（`set_xxx` / `mark_xxx`）仍用
//! 位置参数，不值得包装。

use serde_json::Value;

/// `Store::append_task_event` 入参：一条编排/调度事件。
///
/// `kind` 是事件语义（如 `task.verdict`），`category` 是发出方角色
/// （`EVENT_CATEGORIES`）——两者曾经都是裸 `&str`，位置填反不会被发现。
#[derive(Debug, Clone, Copy)]
pub struct TaskEventInput<'a> {
    pub project_id: &'a str,
    pub scope_id: Option<&'a str>,
    pub task_id: Option<&'a str>,
    pub kind: &'a str,
    pub category: &'a str,
    pub message: &'a str,
    pub payload: Option<&'a Value>,
    /// 幂等键：同 key 重复写入只保留第一条。
    pub dedupe_key: Option<&'a str>,
}

/// `Store::create_schedule` 入参：一条定时。
#[derive(Debug, Clone, Copy)]
pub struct ScheduleInput<'a> {
    pub project_id: &'a str,
    pub pack_id: &'a str,
    pub flow: &'a str,
    pub name: &'a str,
    pub cron: &'a str,
    pub output: Option<&'a str>,
    /// 首次触发时间（ms）；`None` 表示 cron 在窗口内无可触发时间。
    pub next_run_at: Option<i64>,
    /// 唤醒收件人（v25，台账 D9b）：建规则的会话；定时触发起的编排 scope 继承该值，
    /// 收敛时落 wake_outbox 作为投递目标。`None` = 无收件人 → 收件箱 + warn 兜底。
    pub notify_session: Option<&'a str>,
}

/// `Store::create_asset` 入参：一条资产账本行。
#[derive(Debug, Clone, Copy)]
pub struct AssetInput<'a> {
    pub project_id: &'a str,
    pub session_id: Option<&'a str>,
    pub name: &'a str,
    pub path: &'a str,
    pub kind: &'a str,
    pub purpose: Option<&'a str>,
    /// `scratch` | `artifact`。
    pub state: &'a str,
    pub size: i64,
    pub content_hash: Option<&'a str>,
    pub origin: &'a str,
}

/// 能力登记 / manifest 编辑入参（两法字段集相同，共用一个结构体）。
#[derive(Debug, Clone, Copy)]
pub struct CapabilityInput<'a> {
    /// `plugin` | `skill`。
    pub kind: &'a str,
    pub id: &'a str,
    pub name: &'a str,
    pub version: Option<&'a str>,
    pub description: Option<&'a str>,
    /// `builtin` | `project` | `user`。
    pub scope: &'a str,
    pub project_id: Option<&'a str>,
    pub path: Option<&'a str>,
    pub manifest: &'a Value,
    pub triggers: &'a [String],
    /// `builtin` | `local` | `community` | `import`。
    pub source: &'a str,
}

/// `Store::record_change_set` 入参：一次文件变更的两侧快照。
#[derive(Debug, Clone, Copy)]
pub struct ChangeSetInput<'a> {
    pub session_id: &'a str,
    pub project_id: Option<&'a str>,
    pub task_id: Option<&'a str>,
    pub path: &'a str,
    /// `create` | `modify` | `delete`。
    pub kind: &'a str,
    pub hash_before: Option<&'a str>,
    pub hash_after: Option<&'a str>,
    /// 超长的文本会被截断落库（见 `truncate_change_text`）。
    pub before_text: Option<&'a str>,
    pub after_text: Option<&'a str>,
}

/// `Store::upsert_endpoint` 入参：一个模型端点。
#[derive(Debug, Clone, Copy)]
pub struct EndpointInput<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub base_url: &'a str,
    pub api_kind: &'a str,
    /// keyring 引用名；明文密钥从不入库。
    pub api_key_ref: Option<&'a str>,
    pub models: &'a [String],
    /// true 时先把其它端点降级为非默认。
    pub make_default: bool,
}

/// `Store::create_inbox_item` 入参：一条收件箱条目。
#[derive(Debug, Clone, Copy)]
pub struct InboxItemInput<'a> {
    pub project_id: &'a str,
    pub session_id: Option<&'a str>,
    /// `risk` | `blocked` | `notice`。
    pub kind: &'a str,
    pub title: &'a str,
    pub reason: Option<&'a str>,
    /// `low` | `medium` | `high`。
    pub risk: &'a str,
    pub payload: Option<&'a Value>,
    pub source: Option<&'a str>,
}

/// `Store::set_kn_verdict` 入参：一条知识真值裁决（W1）。
#[derive(Debug, Clone, Copy)]
pub struct KnVerdictInput<'a> {
    pub card_id: &'a str,
    /// `unverified` | `confirmed` | `rejected` | `superseded`（`stale` 读侧现算，不可提交）。
    pub status: &'a str,
    /// 乐观并发：`None` = 新建（无记录 → 有记录）；`Some(s)` = 当前态为 `s` 才更新。
    pub from_status: Option<&'a str>,
    pub superseded_by: Option<&'a str>,
    pub evidence_asset: Option<&'a str>,
    /// 白名单：`user` | `kernel` | `capability:<id>`；白名单外一律拒。
    pub decided_by: &'a str,
    pub note: Option<&'a str>,
}

/// `Store::add_kn_provenance` 入参：一条结构化出处行（W1 无生产写路径）。
#[derive(Debug, Clone, Copy)]
pub struct KnProvenanceInput<'a> {
    pub card_id: &'a str,
    /// `source` | `snapshot_doc` | `asset` | `web` | `message`。
    pub kind: &'a str,
    pub ref_id: Option<&'a str>,
    pub doc_hash: Option<&'a str>,
    pub quote_text: &'a str,
    pub quote_offset: Option<i64>,
    pub verified_at: Option<i64>,
}

/// `Store::upsert_permission_grant` 入参：一条授权（幂等 upsert）。
#[derive(Debug, Clone, Copy)]
pub struct GrantInput<'a> {
    pub id: &'a str,
    pub session_id: &'a str,
    pub kind: &'a str,
    /// 文件类授权的路径范围；MCP 类为 `None`。
    pub scope: Option<&'a str>,
    pub server: Option<&'a str>,
    pub tool: Option<&'a str>,
    pub source: Option<&'a str>,
    pub origin: &'a str,
}

/// `Store::insert_permission_request` 入参：一条待审批请求。
#[derive(Debug, Clone, Copy)]
pub struct PermissionRequestInput<'a> {
    pub id: &'a str,
    pub session_id: &'a str,
    pub kind: &'a str,
    /// 一行摘要，直接展示在审批卡片上。
    pub summary: &'a str,
    pub detail: &'a str,
    pub scope: &'a str,
    /// 批准后自动写入的授权内容。
    pub grant_json: Option<&'a str>,
}

/// `Store::create_task` 入参：一条 llm / command 子任务。
#[derive(Debug, Clone, Copy)]
pub struct TaskInput<'a> {
    pub scope_id: &'a str,
    pub title: &'a str,
    /// 任务正文（v26）：执行与语义核对共用的任务定义；None = 回退用标题。
    pub description: Option<&'a str>,
    pub model: Option<&'a str>,
    /// 角色绑定键（D5）：worker 据此查 `orch.roleBindings` 解析模型与角色
    /// prompt；None = 未绑定。绑定缺失 / 模型名未知在解析期回落，不在创建期拒。
    pub role: Option<&'a str>,
    pub parent_session_id: Option<&'a str>,
    /// "llm" | "command"
    pub kind: &'a str,
    pub command: Option<&'a str>,
}

/// `Store::create_scope` 入参：一个编排范围。
#[derive(Debug, Clone, Copy)]
pub struct ScopeInput<'a> {
    pub project_id: &'a str,
    pub name: &'a str,
    pub mode: &'a str,
    pub join_semantics: &'a str,
    pub max_tasks: i64,
    pub concurrency: i64,
    pub budget: &'a Value,
    pub source: &'a str,
    /// 收敛唤醒收件人（D9）：会话创建的编排 = 父会话；无收件人传 None（收敛时进收件箱）。
    pub notify_session: Option<&'a str>,
    /// 工作区隔离方式（v27）：`none` | `worktree`；取值校验在 `create_scope`。
    pub isolation: &'a str,
}

/// `Store::add_message_typed` 入参：一条带类型的消息。
#[derive(Debug, Clone, Copy)]
pub struct MessageInput<'a> {
    pub session_id: &'a str,
    pub role: &'a str,
    pub content: &'a str,
    pub usage: Option<&'a Value>,
    pub reasoning: Option<&'a str>,
    pub tool_json: Option<&'a Value>,
    /// `text` | `system` | `approval` | `plan`；`summary` 为 `/compact` 存量写入。
    /// 其余（`spec` / `dispatch` / `verify` / `skill`）已按 §26.1 的 D1 裁定降级为
    /// tool 卡或 markdown，不再新增生产者。
    pub kind: &'a str,
    /// 幂等键（v20）：同一会话内同键只保留一行。approval 卡靠它实现「同一 requestId
    /// 的终态走 UPDATE、不追加新行」。普通消息传 `None`（不受部分唯一索引约束）。
    pub dedup_key: Option<&'a str>,
}

/// `Store::insert_trash_item` 入参：一条回收站条目。
#[derive(Debug, Clone, Copy)]
pub struct TrashItemInput<'a> {
    pub session_id: &'a str,
    pub project_id: Option<&'a str>,
    pub original_path: &'a str,
    pub stored_path: &'a str,
    pub kind: &'a str,
    pub size: i64,
    pub hash: Option<&'a str>,
    pub expires_at: i64,
    pub approval: &'a str,
    pub asset_id: Option<&'a str>,
}
