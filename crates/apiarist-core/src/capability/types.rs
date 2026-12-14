//! capability：types。

use serde::{Deserialize, Serialize};

/// 写意图声明：相对会话工作目录的目标路径 + 可选用途。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WriteEffectDecl {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purpose: Option<String>,
}

/// 工作流动作声明：编排标题、模式与子任务上限。
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WorkflowEffectDecl {
    pub title: String,
    #[serde(default = "default_workflow_mode")]
    pub mode: String,
    #[serde(default = "default_workflow_max_tasks")]
    pub max_tasks: i64,
}

pub(crate) fn default_workflow_mode() -> String {
    "fanout".into()
}

pub(crate) fn default_workflow_max_tasks() -> i64 {
    3
}

/// 装配后的命令贡献点（会话命令 / `/slug`）。
///
/// **命令描述契约 v2**：
/// - Skill 命令的正文来自激活时读取的 `SKILL.md`，不在 manifest 里重复声明；
/// - 插件命令可选声明 `prompt`（纯文本执行说明，≤[`COMMAND_PROMPT_MAX`]），
///   内核把它作为本轮 system 指令注入，**不执行插件代码**；
/// - 插件命令可选声明 `effect`（[`COMMAND_EFFECTS`]）与对应的 `write` / `workflow`
///   数据；声明只描述意图，映射到内核既有能力（写意图仲裁 / 编排创建）；
/// - 声明 ≠ 授权：每次执行仍按会话、路径、项目与破坏性逐次裁决；
/// - 没有执行体的贡献点仍然可被发现，但请求执行时明确拒绝，不伪装成功。
#[derive(Debug, Clone, Serialize)]
pub struct CommandContribution {
    pub capability_id: String,
    pub kind: String,
    pub slug: String,
    pub title: String,
    pub description: Option<String>,
    pub triggers: Vec<String>,
    pub risk: String,
    /// 插件命令的声明式执行说明；Skill 命令为 None。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// 命令影响声明（契约 v2）；默认 `none`。
    pub effect: String,
    /// `effect = write-intent` 时的写意图声明。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub write: Option<WriteEffectDecl>,
    /// `effect = workflow-action` 时的编排动作声明。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workflow: Option<WorkflowEffectDecl>,
}

/// 一次斜杠命令解析结果，只来自已启用能力的装配结果。
#[derive(Debug, Clone)]
pub struct ResolvedCommand {
    pub contribution: CommandContribution,
    /// Skill 激活时读取的 `SKILL.md` 正文；插件命令为 None。
    pub skill_content: Option<String>,
}

/// 装配后的视图贡献点（挂到稳定插槽）。
///
/// **视图描述契约 v1**（登记、装配、渲染三方共用）：
/// - `slot`：必须属于 [`VIEW_SLOTS`]，决定挂载位置，插件不得新增一级导航；
/// - `view`：插槽内唯一标识，匹配 `^[a-z0-9][a-z0-9-_]*$`；
/// - `title`：只读标题，空值回退为 `view`；
/// - `content` / `items`：只读纯文本，上限见 [`VIEW_CONTENT_MAX`] /
///   [`VIEW_ITEMS_MAX`] / [`VIEW_ITEM_MAX`]；
/// - 契约**不包含**任何可执行 UI、脚本、样式或外部资源引用。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewContribution {
    pub capability_id: String,
    pub kind: String,
    pub slot: String,
    pub view: String,
    pub title: String,
    /// 视图正文：纯文本，只读渲染，不含标记语言或脚本。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// 视图条目：纯文本列表，逐条只读展示。
    #[serde(default)]
    pub items: Vec<String>,
}

/// 一次运行时装配结果；`problems` 记录被跳过的声明，不阻断其余能力。
#[derive(Debug, Clone, Default, Serialize)]
pub struct Assembly {
    pub commands: Vec<CommandContribution>,
    pub views: Vec<ViewContribution>,
    pub problems: Vec<String>,
}

/// Skill 激活时读取的正文与文件清单（FR-CAP-05 的 ACTIVATION 阶段）。
#[derive(Debug, Clone, Serialize)]
pub struct SkillDocument {
    pub path: String,
    pub content: String,
    pub files: Vec<String>,
}
