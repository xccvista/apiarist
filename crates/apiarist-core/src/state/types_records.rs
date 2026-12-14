use serde::{Deserialize, Serialize};

/// 资产引用信号（FR-ASSET-12：必须可追溯到具体会话 / 需求 / 命令）。
#[derive(Debug, Clone, Serialize)]
pub struct AssetRefRow {
    pub id: String,
    pub asset_id: String,
    pub kind: String,
    pub ref_id: String,
    pub note: Option<String>,
    pub at: i64,
}

/// 资产时间线（只追加）。
#[derive(Debug, Clone, Serialize)]
pub struct AssetEventRow {
    pub seq: i64,
    pub asset_id: String,
    pub action: String,
    pub detail: Option<serde_json::Value>,
    pub at: i64,
}

/// 项目资产配额快照（FR-ASSET-04：活跃与冷归档体积分列）。
#[derive(Debug, Clone, Serialize)]
pub struct AssetStats {
    pub project_id: String,
    pub total: i64,
    pub scratch: i64,
    pub artifact: i64,
    pub archived: i64,
    pub deleted: i64,
    pub tombstone: i64,
    pub active_bytes: i64,
    pub archived_bytes: i64,
    pub trash_bytes: i64,
}

/// 需求（Spec）行；知识投影挂在需求下，按项目隔离。
#[derive(Debug, Clone, Serialize)]
pub struct SpecRow {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub status: String,
    pub created_at: i64,
}

/// 需求修订（`spec_revisions`）：链路固定基于某个修订，避免跨版本自动迁移。
#[derive(Debug, Clone, Serialize)]
pub struct SpecRevisionRow {
    pub id: String,
    pub spec_id: String,
    pub rev: i64,
    pub source_path: Option<String>,
    pub content_hash: String,
    pub created_at: i64,
}

/// 需求条目（`spec_requirements`）：链路投影的主键。
#[derive(Debug, Clone, Serialize)]
pub struct SpecRequirementRow {
    pub id: String,
    pub spec_rev_id: String,
    pub key: String,
    pub title: String,
    pub acceptance: Option<String>,
}

/// 需求链路引用（`requirement_links`）：只做引用，不复制事实。
#[derive(Debug, Clone, Serialize)]
pub struct RequirementLinkRow {
    pub id: i64,
    pub req_id: String,
    pub kind: String,
    pub ref_id: String,
    pub segment: String,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionRow {
    pub id: String,
    pub name: String,
    pub provider_ref: Option<String>,
    pub model: Option<String>,
    pub created_at: String,
    pub updated_at: String,
    pub ended_at: Option<String>,
    pub status: String,
    pub message_count: i64,
    pub last_snippet: Option<String>,
    /// 会话绑定的独立工作目录（绝对路径）；None = 遗留会话，首次 prompt 时懒分配。
    pub working_dir: Option<String>,
    /// 会话归属项目（v6）；None = 尚未归属（启动时补默认项目）。
    pub project_id: Option<String>,
    /// 创建时固定的行业包修订（v11）；None = 项目未绑定行业包。
    pub industry_rev: Option<i64>,
    /// 该会话产出的资产数（排除已删除）。
    pub asset_count: i64,
    /// #130 未读条数：游标 `last_read_at` 之后由助手侧产生的消息条数。
    /// 「打开过即已读」由 `session/mark_read` 推进游标，视图不自己数。
    pub unread_count: i64,
    /// 会话出身（v28）：`main` = 用户会话，`worker` = 编排子任务的执行会话。
    ///
    /// 用列而不是 `name LIKE 'worker: %'`：name 是展示字段，会被改名改写，
    /// 出身是结构事实。**初期不进 RPC JSON**——先让账本有这一维，出口等消费方出现再说。
    pub kind: String,
}

/// 会话任务清单里的一条任务（v21 `session_plan.items_json`）。
/// 字段名即落库形态与视图 `plan_items` 的渲染契约。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanTask {
    pub text: String,
    pub done: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MessageRow {
    pub id: i64,
    pub session_id: String,
    pub role: String,
    pub content: String,
    /// 模型思考过程（reasoning_content），与正文分存；None = 该消息没有思考内容。
    pub reasoning: Option<String>,
    pub usage: Option<serde_json::Value>,
    pub created_at: String,
    /// 工具元数据：assistant 行存 {"toolCalls":[{id,name,arguments}]}；
    /// tool 行存 {"toolCallId","name","arguments","ok"}。普通消息为 None。
    pub tool_json: Option<serde_json::Value>,
    /// 消息类型（v8）：text | system | summary | plan | spec | dispatch | verify | approval。
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EndpointRow {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub api_kind: String,
    pub api_key_ref: Option<String>,
    pub models: Vec<String>,
    pub is_default: bool,
    pub created_at: String,
}

/// 无 lease 的短写在进程崩溃后的回收阈值（ADR 0013 D1）。
pub const WRITE_INTENT_STALE_MS: i64 = 30_000;
/// 长任务显式升级 lease 的上下限（5s–10min）；越界按边界夹紧。
pub const WRITE_INTENT_MIN_LEASE_MS: i64 = 5_000;
pub const WRITE_INTENT_MAX_LEASE_MS: i64 = 600_000;
/// 排队项空闲回收：排队会话长时间不重试时让出位置，避免队头阻塞。
pub const WRITE_INTENT_QUEUE_STALE_MS: i64 = 120_000;

/// 共享路径写意图（ADR 0013 D1）。
#[derive(Debug, Clone, Serialize)]
pub struct WriteIntentRow {
    pub id: String,
    pub session_id: String,
    pub path: String,
    pub state: String,
    pub baseline_hash: Option<String>,
    pub lease_until: Option<i64>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 推送唤醒外呼行（v24 `wake_outbox`，台账 D9）：收敛时同事务落库，relay 投递后标 delivered。
#[derive(Debug, Clone)]
pub struct WakeRow {
    pub id: i64,
    pub scope_id: String,
    pub session_id: String,
    /// 一期唯一取值 `scope_terminal`。
    pub reason: String,
    pub created_at: i64,
}
