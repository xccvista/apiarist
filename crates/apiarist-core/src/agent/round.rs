//! 一轮流式输出的收集与 assistant 落库：**主会话与编排 worker 共用这一份**。
//!
//! 这两个步骤各自有独立的不变量，且都不依赖 `App`，因此能从 `endpoint` 抽出来共用：
//!
//! - [`collect_round`] 只做累积与转发，**不碰数据库**，因此可以用假流单独验证
//!   （分片合并、兜底 id、空名过滤、取消与错误中断）；
//! - [`persist_assistant_row`] 负责「assistant 行该不该写、写什么」这条持久化规则
//!   （带 tool_calls 时正文为空也必须写，否则下轮 tool 结果悬空）。
//!
//! # 为什么必须共用而不是各写一份
//!
//! 编排 worker 曾经自带一份 `collect_round` 副本，而副本抄漏了 `finish` 与
//! `interrupted`：worker 于是无从知道「这一轮是被 `max_tokens` 截断的」，
//! 也无法区分「用户取消」与「流内错误」。这两份代码一旦各自维护，漂移必然重演。
//!
//! 工具批执行（[`crate::agent::tools::run_tool_batch`]）也在本模块之外：它要登记审批卡、
//! 要落库、要发帧，依赖面比这两个纯函数宽，但它同样已经是两条路径共用的唯一一份。

use crate::state::Store;

use anyhow::Result;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use tokio::sync::{mpsc, watch};

use crate::endpoint::notification_frame;
use crate::provider::{Delta, ToolCall};

/// 一轮流式输出收集完的结果。
pub(crate) struct CollectedRound {
    /// 正文增量按到达顺序拼接。
    pub assistant: String,
    /// 思考内容增量（部分服务单独下发，不能混进正文）。
    pub reasoning: String,
    /// 本轮的 tool_calls：按 `index` 合并分片、补兜底 id、丢掉没有函数名的空分片。
    pub calls: Vec<ToolCall>,
    /// 服务端上报的 usage（取本轮最后一次）。
    pub usage: Option<Value>,
    /// 结束原因；`length` 表示被 `max_tokens` 截断。
    pub finish: Option<String>,
    /// `Some("cancelled")` 或错误文本：本轮未能正常收尾。
    pub interrupted: Option<String>,
}

/// 消费一轮的流式响应。
///
/// 取消（`session/cancel`）与流内错误都只记录在返回值的 `interrupted` 上，
/// 不在本函数里提前返回 —— 调用方需要先把已收到的部分文本落库再决定去哪儿。
///
/// `out_tx` 允许是「接收端已 drop」的一次性通道（编排 worker 就是这样）：发帧失败
/// 即对端消失，不阻断收集。
pub(crate) async fn collect_round(
    mut rx: mpsc::Receiver<Result<Delta>>,
    cancel_rx: &mut watch::Receiver<bool>,
    out_tx: &mpsc::Sender<String>,
    session_id: &str,
    round: usize,
) -> CollectedRound {
    let mut assistant = String::new();
    let mut reasoning = String::new();
    // 流式 tool_calls 按 index 累积：id / name / arguments 都可能分片到达
    let mut pending_calls: BTreeMap<usize, ToolCall> = BTreeMap::new();
    let mut usage: Option<Value> = None;
    let mut finish: Option<String> = None;
    let mut interrupted: Option<String> = None;

    while let Some(item) = tokio::select! {
        item = rx.recv() => item,
        _ = cancel_rx.changed() => { interrupted = Some("cancelled".into()); None }
    } {
        match item {
            Ok(Delta::Content { text }) => {
                assistant.push_str(&text);
                let _ = out_tx
                    .send(notification_frame(
                        "session/update",
                        json!({ "sessionId": session_id, "delta": { "text": text } }),
                    ))
                    .await;
            }
            Ok(Delta::Reasoning { text }) => {
                reasoning.push_str(&text);
                let _ = out_tx
                    .send(notification_frame(
                        "session/update",
                        json!({ "sessionId": session_id, "delta": { "reasoning": text } }),
                    ))
                    .await;
            }
            Ok(Delta::ToolCall {
                index,
                id,
                name,
                arguments,
            }) => {
                let e = pending_calls.entry(index).or_insert_with(|| ToolCall {
                    id: String::new(),
                    call_type: "function".into(),
                    function: Default::default(),
                });
                if let Some(i) = id.filter(|s| !s.is_empty()) {
                    e.id = i;
                }
                if let Some(n) = name {
                    e.function.name.push_str(&n);
                }
                e.function.arguments.push_str(&arguments);
            }
            Ok(Delta::FinishReason { reason }) => finish = Some(reason),
            Ok(Delta::Usage { usage: u }) => usage = Some(u),
            Ok(Delta::Done) => break,
            Err(e) => {
                interrupted = Some(e.to_string());
                break;
            }
        }
    }

    // 补兜底 id（部分服务端不给 tool_call id），并丢弃没有函数名的空分片
    let mut calls: Vec<ToolCall> = pending_calls
        .into_values()
        .filter(|c| !c.function.name.trim().is_empty())
        .collect();
    for (i, c) in calls.iter_mut().enumerate() {
        if c.id.is_empty() {
            c.id = format!("call_{round}_{i}");
        }
    }

    CollectedRound {
        assistant,
        reasoning,
        calls,
        usage,
        finish,
        interrupted,
    }
}

/// 本轮的 tool_calls 是否被 `max_tokens` 截断到参数 JSON 不完整。
///
/// `finish=length` 且任一调用的 `arguments` 不是合法 JSON，即为截断。这种轮
/// **不能落库**：残缺的 `tool_calls` 进了历史，下一轮请求会被服务端整单拒绝
/// （400 `arguments is not JSON`），任务直接烧穿。调用方应整轮作废并报
/// `max_tokens`，让适配层走「继续」续跑。
pub(crate) fn truncated_tool_calls(round: &CollectedRound) -> bool {
    round.finish.as_deref() == Some("length")
        && round
            .calls
            .iter()
            .any(|c| serde_json::from_str::<Value>(&c.function.arguments).is_err())
}

/// 落库本轮的 assistant 行。
///
/// 规则：正文、思考、tool_calls 三者全空才不写。带 tool_calls 时**即便正文为空
/// 也必须写**，否则下一轮上下文里的 tool 结果找不到对应的调用方。
///
/// 入参是 `&Store` 而不是 `&Arc<App>`：编排 worker 复用它时手里只有
/// `LlmWorker.store`，没有 `App`。这里本来就只碰 store，不必假装需要整个应用上下文。
pub(crate) fn persist_assistant_row(
    store: &Store,
    session_id: &str,
    round: &CollectedRound,
    model: &str,
) -> Result<()> {
    let tool_meta = if round.calls.is_empty() {
        None
    } else {
        Some(json!({
            "toolCalls": round.calls.iter().map(|c| json!({
                "id": c.id, "name": c.function.name, "arguments": c.function.arguments
            })).collect::<Vec<_>>()
        }))
    };
    // usage 打上模型标签（v26）：占用度量以 usage.prompt_tokens 为精确基线，而分词器
    // 随模型变。标签让「上一条 assistant 的 usage」能核对是否与当前模型同源，
    // 跨模型切换后旧基线自动失效（回退估算，见 context_guard::measure）。
    let usage = round.usage.as_ref().map(|u| {
        let mut v = u.clone();
        if let Some(obj) = v.as_object_mut() {
            obj.insert("__model".to_string(), json!(model));
        }
        v
    });
    let reasoning = (!round.reasoning.is_empty()).then_some(round.reasoning.as_str());
    if !round.assistant.is_empty() || tool_meta.is_some() || reasoning.is_some() {
        store.add_message_full(
            session_id,
            "assistant",
            &round.assistant,
            usage.as_ref(),
            reasoning,
            tool_meta.as_ref(),
        )?;
    }
    Ok(())
}
