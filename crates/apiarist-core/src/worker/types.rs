//! worker：结果与窗口批类型。

use crate::state::SessionRow;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;

use super::truncate;

/// 派发面透传的执行上下文（D2）。
pub struct ExecCtx<'a> {
    /// 调度器为本次子任务创建的 worker 子会话；None = 建会话失败，
    /// LLM 后端降级为单次补全（无工具循环、无会话历史）。
    pub worker_session: Option<&'a SessionRow>,
    /// DAG 直接上游已完成任务的上下文摘录（v26）：空串 = 无上游或不注入。
    /// 单次补全降级路径没有工作目录语义，这里只带上游结果。
    pub upstream: &'a str,
    /// 命令子任务的工作目录（v27 worktree 隔离）：Some = 跑在任务专属 worktree 里；
    /// None = 跑在项目根目录（接入隔离前的既有行为）。llm 路径不走这里——
    /// 它的工作目录已经绑在 worker 子会话的 `working_dir` 上。
    pub work_dir: Option<&'a Path>,
}

/// 编排子任务的统一返回抽象：模型补全与命令执行共用同一结构。
///
/// 大输出（如 curl 的全量 stdout）不整体进库、不进事件：`summary` 只放结构化要点，
/// `data` 只放元数据（退出码 / 耗时 / 字节数），全文或有界摘录进 `artifacts` 另存。
#[derive(Debug, Clone, Serialize)]
pub struct TaskResult {
    /// "model" | "command"
    pub kind: String,
    /// "succeeded" | "failed"
    pub status: String,
    /// 结构化摘要：model=完成声明要点；command=退出码+耗时+头尾摘录。
    pub summary: String,
    /// 结构化元数据：model={model, endpoint, usage}；command={command, exit_code, duration_ms, ...}。
    pub data: Value,
    /// 产物引用（全文 / 摘录在此另存，不进 claim / evidence）。
    pub artifacts: Vec<Value>,
}

impl TaskResult {
    /// claim 落库形态：保留 `text` 口径（语义核对提示与确定性 harness 读它），附执行状态。
    pub fn claim(&self) -> Value {
        json!({
            "text": self.summary,
            "source": self.kind,
            "status": self.status,
            "model": self.data.get("model").cloned().unwrap_or(Value::Null),
        })
    }

    /// evidence 落库形态：紧凑证据（只有摘要与元数据，全文经 artifacts 引用）。
    pub fn evidence(&self) -> Value {
        json!([{
            "kind": "task_result",
            "status": self.status,
            "summary": truncate(&self.summary, 500),
            "data": self.data,
            "artifact_count": self.artifacts.len(),
        }])
    }
}

/// 一次执行交付。
#[derive(Debug, Clone)]
pub struct WorkOutcome {
    pub result: TaskResult,
}

/// 核对结论三态（ADR 0041 D3）：区分“通过”“不合格”与“证据/调用不足以定论”。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifyVerdict {
    Pass,
    Fail,
    Unknown,
}

/// 一次语义核对结论。
#[derive(Debug, Clone)]
pub struct VerifyOutcome {
    pub verdict: VerifyVerdict,
    pub reason: String,
    pub model: String,
    /// 核对模型与作者模型不同（独立核对路径）；回退或未配 review 绑定为 false。
    pub independent: bool,
    /// review 绑定不可用而回退到 `resolve_for` 时记录原因，随事件留痕。
    pub review_fallback_reason: Option<String>,
}

/// 合并窗口内的一条事件（只保留语义核对需要的字段）。
#[derive(Debug, Clone)]
pub struct WindowEvent {
    pub seq: i64,
    pub kind: String,
    pub category: String,
    pub message: String,
}

/// 一个项目在一个合并窗口内的事件批次：窗口内只做一次语义核对。
#[derive(Debug, Clone)]
pub struct WindowBatch {
    pub project_id: String,
    pub events: Vec<WindowEvent>,
}

/// 合并窗口语义核对的结论。只产出摘要/建议，不直接改写任务终态。
#[derive(Debug, Clone)]
pub struct WindowOutcome {
    pub summary: String,
    pub model: String,
}
