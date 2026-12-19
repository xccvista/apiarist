//! 一轮执行的策略参数：**主会话与编排 worker 的全部差异都收在这里**。
//!
//! 裁定出处：2026-12-08「worker 与主 agent 本质一样，都是一等公民」。执行循环只有一
//! 份，循环体内不允许出现 `if worker` 这类分支——凡是两条路径不同的地方，都表达成
//! [`TurnPolicy`] / [`TurnSampling`] 的字段，由调用方填。
//!
//! # 哪些差异是真的、哪些是假的
//!
//! - **真的**：免审批（worker 无人值守，审批卡没人应答，挂满 300s 只烧预算）、
//!   工具禁用集（worker 不能递归建编排、不能自批合并）、采样与预算（worker 恒低温度、
//!   大输出预算；主会话走会话覆盖与进程配置）。
//! - **假的**：发不发 UI 帧。worker 传的是一条接收端已 drop 的通道，发帧即「对端消失」，
//!   本就不阻断执行——所以它不需要一个 `emit_frames: bool` 开关，只需要一条死通道。

use tokio::sync::mpsc;

use crate::tools::Sandbox;

/// 被禁用的工具及其拒绝文案。
///
/// 定义过滤与调用拦截**共用这一份**：只在过滤处删定义，模型仍可能硬调一个没给它的
/// 工具名；只在拦截处拒，模型会反复试。两处名单一旦漂移就是漏洞。
pub struct DeniedTool {
    /// 工具名。
    pub name: &'static str,
    /// 拒绝时回给模型的中文说明（要告诉它该怎么做，不只是说不行）。
    pub message: &'static str,
}

/// 工具名是否在禁用集里，命中则返回拒绝文案。
pub fn denied_message<'a>(tools: &'a [DeniedTool], name: &str) -> Option<&'a str> {
    tools.iter().find(|d| d.name == name).map(|d| d.message)
}

/// 工具定义是否不在禁用集里。
pub fn tool_allowed(defs: &[serde_json::Value], tools: &[DeniedTool]) -> Vec<serde_json::Value> {
    defs.iter()
        .filter(|d| {
            let name = d
                .pointer("/function/name")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            denied_message(tools, name).is_none()
        })
        .cloned()
        .collect()
}

/// 一轮执行的策略。
pub struct TurnPolicy<'a> {
    /// 免审批：工具调用不进审批收件箱，只落审计（编排 worker 恒 true）。
    pub audit_only: bool,
    /// 工具禁用集。主会话传空切片。
    pub deny_tools: &'a [DeniedTool],
    /// 下行帧去向。worker 传接收端已 drop 的通道。
    pub out_tx: &'a mpsc::Sender<String>,
    /// 编排任务 id：审计与授权门要知道「这次工具调用属于哪个任务」。
    pub orch_task_id: Option<&'a str>,
    /// 编排 scope id。
    pub orch_scope_id: Option<&'a str>,
    /// 工具循环轮次上限。
    pub max_rounds: usize,
    /// 是否向模型暴露工具定义。默认 true；worker 收尾摘要轮置 false，
    /// 不给工具、只要求纯正文收尾（避免继续调工具烧轮次）。
    pub tools_enabled: bool,
}

/// 采样与输出预算：**显式字段，不从进程配置隐式取**。
///
/// 两条路径本来就不同（worker 恒低温度 + 大输出预算；主会话走会话覆盖 + `AppConfig`），
/// 隐式取值只会让「这一轮到底用了什么参数」变得要靠读代码推断。
pub struct TurnSampling {
    /// 采样温度；`None` 交给服务端默认。
    pub temperature: Option<f64>,
    /// 单轮输出预算（token）。实际下发时取它与档位下限的较大值。
    pub max_tokens: u32,
    /// 思考强度；`None` 由档位默认值决定。
    pub reasoning_effort: Option<String>,
    /// 上下文保留条数上限（`build_messages` 用）。
    pub max_context_messages: i64,
    /// 自动压缩触发阈值（占模型窗口的百分比，1-100）。
    pub compact_threshold_pct: u8,
}

/// 发起一轮所需的全部输入。
///
/// 刻意**不含** `App`：执行循环只认 [`crate::agent::AgentRuntime`] 加这里传进来的东西。
pub struct TurnRequest<'a> {
    pub(crate) binding_revision: Option<crate::knowledge::delivery::BindingAtTurn>,
    /// 会话 id。历史与工具结果都落在这个会话名下。
    pub session_id: &'a str,
    /// 会话行：上下文度量要它的 `model` 标签，压缩要知道它是谁。
    /// `working_dir` 也从这里取（适配层须先确保它已分配并落库）。
    pub session: &'a crate::state::SessionRow,
    /// 模型端点。
    pub endpoint: &'a crate::state::EndpointRow,
    /// 端点 API key（可能为空）。借用语义：调用方持有 `String`，这里只借一层。
    pub api_key: Option<&'a str>,
    /// 模型名。参与端点能力探测的缓存键。
    pub model: &'a str,
    /// 本轮 system 提示（由适配层组装：命令贡献点 / 角色 prompt / 任务卡等）。
    pub system_prompt: &'a str,
    /// 该端点该模型的工具契约档位与视觉能力（适配层探测后传入）。
    pub caps: crate::tool_profile::EndpointCaps,
    pub sampling: TurnSampling,
    pub policy: TurnPolicy<'a>,
}

impl TurnRequest<'_> {
    /// 跨会话写硬边界：两边都从状态库推导，口径一致。
    pub fn sandbox(&self, runtime: &crate::agent::AgentRuntime) -> Sandbox {
        Sandbox::from_store(&runtime.store)
    }
}
