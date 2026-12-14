//! 工具批执行：切段、执行、落库与发帧（A5 卡2 自 `agent/tools.rs` 拆出）。
//! 只读段（连续 ≥2 个只读登记调用）经 `join_all` 并行执行；写侧与未登记工具
//! （fail-closed）仍走串行路径。落库顺序、取消补位语义、帧契约与并行化前一致。

use anyhow::Result;
use futures_util::future::join_all;
use serde_json::Value;
use std::path::Path;
use tokio::sync::{mpsc, watch};

use crate::agent::policy::{denied_message, DeniedTool, TurnPolicy};
use crate::agent::runtime::AgentRuntime;
use crate::endpoint::notification_frame;
use crate::provider::ToolCall;
use crate::state::Store;
use crate::tools::{self, Sandbox, ToolEnv, ToolOutcome};

/// 推给视图的工具输出预览长度（完整结果仍落库、仍进模型上下文）。
const TOOL_NOTIFY_CHARS: usize = 2000;

/// 本轮工具批的执行结果。
pub(crate) enum ToolBatch {
    /// 全部执行完，可以进入下一轮。
    Done,
    /// 本轮被取消；剩余调用已补「未执行」结果。
    Cancelled,
}

/// 构造工具执行环境：依赖来自运行时，差异来自策略。
///
/// `audit_only` 决定是否走审批；编排 worker 恒 true（无人值守，审批卡没人应答）。
pub(crate) fn tool_env<'a>(
    rt: &'a AgentRuntime,
    policy: &'a TurnPolicy<'a>,
    session_id: &'a str,
    working_dir: &Path,
    sandbox: &Sandbox,
) -> ToolEnv<'a> {
    ToolEnv {
        session_id,
        working_dir: working_dir.to_path_buf(),
        sandbox: sandbox.clone(),
        broker: &rt.broker,
        out_tx: policy.out_tx,
        mcp: Some(rt.mcp.as_ref()),
        store: rt.store.as_ref(),
        audit_only: policy.audit_only,
        orch_task_id: policy.orch_task_id,
        orch_scope_id: policy.orch_scope_id,
    }
}

/// 把本轮调用切成执行段：连续只读调用合并为一段（可并行），其余各自成独立
/// 单调用段。返回 `(start, end)` 左闭右开下标对，无缝无叠覆盖 `[0, calls.len())`。
///
/// fail-closed：未在 [`crate::tools::is_read_only`] 登记的工具一律按写侧处理——
/// 宁可串行，不可误并行（裁定清单见 `defs::READ_ONLY_TOOLS`）。
pub(super) fn read_segments(calls: &[ToolCall]) -> Vec<(usize, usize)> {
    let mut segments = Vec::new();
    let mut start = 0;
    while start < calls.len() {
        let end = if tools::is_read_only(calls[start].function.name.trim()) {
            let mut end = start + 1;
            while end < calls.len() && tools::is_read_only(calls[end].function.name.trim()) {
                end += 1;
            }
            end
        } else {
            start + 1
        };
        segments.push((start, end));
        start = end;
    }
    segments
}

/// 分段执行本轮的 tool_calls：[`read_segments`] 切段，只读段（≥2 调用）并行、
/// 其余走串行路径。每个调用都先发 `start` 通知、执行、再发 `result` 通知并落库；
/// 结果一律按调用顺序落库。取消时给**尚未执行**的调用补一条失败结果，保证
/// `assistant.tool_calls` 与 `tool` 消息一一对应——否则下一轮请求会被服务端判为协议违规。
pub(crate) async fn run_tool_batch(
    rt: &AgentRuntime,
    policy: &TurnPolicy<'_>,
    session_id: &str,
    calls: &[ToolCall],
    cancel_rx: &mut watch::Receiver<bool>,
    working_dir: &Path,
    sandbox: &Sandbox,
) -> Result<ToolBatch> {
    let env = tool_env(rt, policy, session_id, working_dir, sandbox);
    let mut committed = 0usize;
    let mut aborted = false;
    for (start, end) in read_segments(calls) {
        if *cancel_rx.borrow() {
            aborted = true;
            break;
        }
        let cancelled = if end - start >= 2 {
            run_read_segment(policy, session_id, &calls[start..end], &env, cancel_rx).await?
        } else {
            let call = &calls[start];
            notify_tool(policy.out_tx, session_id, "start", call, None, None, &[]).await;
            let outcome = run_one(&env, policy.deny_tools, cancel_rx, call).await;
            let name = call.function.name.trim();
            let outcome = rt.window.unavailable_outcome(session_id, name, outcome);
            commit_outcome(env.store, policy, session_id, call, outcome, cancel_rx).await?
        };
        committed = end;
        if cancelled {
            aborted = true;
            break;
        }
    }
    if aborted {
        // 取消时其余调用也要补结果，保证 assistant tool_calls 与 tool 消息一一对应
        for c in calls.iter().skip(committed) {
            record_tool_result(
                env.store,
                session_id,
                c,
                "（本轮已取消，工具未执行）",
                false,
            )?;
        }
        return Ok(ToolBatch::Cancelled);
    }
    Ok(ToolBatch::Done)
}

/// 并行执行一个只读段：先发全部 `start` 帧，再 `join_all` 并发执行，最后按调用
/// 顺序逐条落库并发 `result` 帧。返回「本段有取消语义」——某工具自报 cancelled，
/// 或取消句柄在执行期间被置位。每个并行任务克隆一份取消句柄（`watch::Receiver`
/// 可 Clone，取消广播到所有克隆）；`join_all` 不附加 `Send` 约束——单任务内并发
/// I/O。中途取消也须把本段全部调用逐条落完：1:1 不变量优先于提前退出。
async fn run_read_segment(
    policy: &TurnPolicy<'_>,
    session_id: &str,
    calls: &[ToolCall],
    env: &ToolEnv<'_>,
    cancel_rx: &watch::Receiver<bool>,
) -> Result<bool> {
    for c in calls {
        notify_tool(policy.out_tx, session_id, "start", c, None, None, &[]).await;
    }
    let outcomes = join_all(calls.iter().map(|c| {
        let mut rx = cancel_rx.clone();
        async move { run_one(env, policy.deny_tools, &mut rx, c).await }
    }))
    .await;
    let mut cancelled = false;
    for (c, outcome) in calls.iter().zip(outcomes) {
        cancelled |= commit_outcome(env.store, policy, session_id, c, outcome, cancel_rx).await?;
    }
    Ok(cancelled)
}

/// 执行单个工具调用。
///
/// 禁用集在 `tools::execute` **之前**拦截：被拦的调用不执行任何工具，因此也不产生
/// `orch.worker.tool` 审计——审计语义是「实际执行了什么工具」。
///
/// 取消检查同样在这里：置位后不再发起新工具调用。
pub(crate) async fn run_one(
    env: &ToolEnv<'_>,
    deny_tools: &[DeniedTool],
    cancel_rx: &mut watch::Receiver<bool>,
    call: &ToolCall,
) -> ToolOutcome {
    if *cancel_rx.borrow() {
        return ToolOutcome::err("任务已取消，工具未执行");
    }
    let name = call.function.name.trim();
    if let Some(msg) = denied_message(deny_tools, name) {
        return ToolOutcome::err(msg);
    }
    match serde_json::from_str::<Value>(&call.function.arguments) {
        Ok(v) if v.is_object() => tools::execute(env, cancel_rx, name, &v).await,
        Ok(_) => ToolOutcome::err("工具参数必须是 JSON 对象"),
        Err(e) => ToolOutcome::err(format!("工具参数不是合法 JSON：{e}")),
    }
}

/// 落一条调用结果并发 `result` 帧（串行与并行段共用，避免两处维护漂移）。
///
/// 返回「本调用有取消语义」：工具自报 cancelled（授权被拒 / 脚本被杀），或取消
/// 句柄在本调用执行期间被置位——后者 `run_one` 只回一条失败结果，不带 cancelled 标记。
async fn commit_outcome(
    store: &Store,
    policy: &TurnPolicy<'_>,
    session_id: &str,
    call: &ToolCall,
    outcome: ToolOutcome,
    cancel_rx: &watch::Receiver<bool>,
) -> Result<bool> {
    let note = if outcome.cancelled {
        "（本轮已取消，工具结果不可用）".to_string()
    } else {
        outcome.output.clone()
    };
    let ok = outcome.ok && !outcome.cancelled;
    // C16：缓存元数据同一份透传给实时事件，实时卡与历史重载卡契约一致。
    let cached_images =
        record_tool_result_with_images(store, session_id, call, &note, ok, &outcome.images)?;
    notify_tool(
        policy.out_tx,
        session_id,
        "result",
        call,
        Some(ok),
        Some(&note),
        &cached_images,
    )
    .await;
    Ok(outcome.cancelled || *cancel_rx.borrow())
}

/// 落一条工具结果（无图像）。保持五参数，调用点可写在一行（行数门禁）。
///
/// 入参是 `&Store`：编排 worker 复用这条路径时手里只有 `LlmWorker.store`。
pub(crate) fn record_tool_result(
    store: &Store,
    session_id: &str,
    call: &ToolCall,
    output: &str,
    ok: bool,
) -> Result<()> {
    record_tool_result_full(store, session_id, call, output, ok, &[]).map(|_| ())
}

/// 落一条带图像的工具结果（C16）。返回写进 `tool_json.images` 的缓存元数据
/// （空 = 无图 / 落盘失败），供实时 `tool/update` 事件透传同一份契约。
pub(crate) fn record_tool_result_with_images(
    store: &Store,
    session_id: &str,
    call: &ToolCall,
    output: &str,
    ok: bool,
    images: &[crate::tools::ToolImage],
) -> Result<Vec<Value>> {
    record_tool_result_full(store, session_id, call, output, ok, images)
}

fn record_tool_result_full(
    store: &Store,
    session_id: &str,
    call: &ToolCall,
    output: &str,
    ok: bool,
    images: &[crate::tools::ToolImage],
) -> Result<Vec<Value>> {
    // C16：图像缓存落盘，`tool_json.images` 只记路径与尺寸（不把 base64 塞进库）。
    let cached = crate::multimodal::persist_all(session_id, images);
    let mut tool_json = serde_json::json!({
        "toolCallId": call.id,
        "name": call.function.name,
        "arguments": call.function.arguments,
        "ok": ok,
    });
    if !cached.is_empty() {
        tool_json["images"] = Value::Array(cached.clone());
    }
    store.add_message_full(session_id, "tool", output, None, None, Some(&tool_json))?;
    Ok(cached)
}

/// 工具开始 / 结束推给视图（完整输出仍落库并进模型上下文，视图只收预览）。
///
/// `images` 为 result 阶段的图像缓存元数据（与落库的 `tool_json.images` 同一份），
/// 空数组不写该键——实时卡与历史重载卡的数据契约保持一致。
pub(crate) async fn notify_tool(
    out_tx: &mpsc::Sender<String>,
    session_id: &str,
    phase: &str,
    call: &ToolCall,
    ok: Option<bool>,
    output: Option<&str>,
    images: &[Value],
) {
    let preview = output.map(|s| {
        let mut t: String = s.chars().take(TOOL_NOTIFY_CHARS).collect();
        if s.chars().count() > TOOL_NOTIFY_CHARS {
            t.push_str("\n…（预览已截断，完整结果在模型上下文）");
        }
        t
    });
    let mut params = serde_json::json!({
        "sessionId": session_id,
        "phase": phase,
        "callId": call.id,
        "name": call.function.name,
        "arguments": call.function.arguments,
        "ok": ok,
        "output": preview,
    });
    if !images.is_empty() {
        params["images"] = Value::Array(images.to_vec());
    }
    let _ = out_tx.send(notification_frame("tool/update", params)).await;
}
