//! capability：consts。

pub const VIEW_SLOTS: &[&str] = &[
    "governance-drawer",
    "inspector",
    "session-sidebar",
    "asset-preview",
];

/// 单个视图正文的最大字符数（纯文本只读展示，防止 manifest 夹带大段内容）。
pub const VIEW_CONTENT_MAX: usize = 4000;
/// 单个视图最多声明的条目数。
pub const VIEW_ITEMS_MAX: usize = 20;
/// 单条条目的最大字符数。
pub const VIEW_ITEM_MAX: usize = 200;
/// 插件命令声明的执行说明最大字符数（纯文本，注入本轮 system，不执行代码）。
pub const COMMAND_PROMPT_MAX: usize = 4000;

/// 命令可声明的影响类型（契约 v2）。只描述意图，不携带可执行代码。
///
/// - `none`：只注入执行说明，不触发内核动作；
/// - `write-intent`：登记写意图（复用 `claim_write_intent`，受路径门控 / 租约 / 审计）；
/// - `workflow-action`：在会话所属项目创建编排 Scope / Task（不新增权限层）。
pub const COMMAND_EFFECTS: &[&str] = &["none", "write-intent", "workflow-action"];
/// 写意图声明路径的最大字符数。
pub const WRITE_EFFECT_PATH_MAX: usize = 512;
/// 写意图声明用途说明的最大字符数。
pub const WRITE_EFFECT_PURPOSE_MAX: usize = 200;
/// 工作流动作声明标题的最大字符数。
pub const WORKFLOW_EFFECT_TITLE_MAX: usize = 200;
