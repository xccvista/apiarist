//! `/compact`：把会话历史压缩成一条摘要并整段替换。

use anyhow::{anyhow, bail, Result};

use crate::provider;
use crate::state::SessionRow;

use super::*;

/// 压缩候选阶梯（B4，机制精华来自 mcode `checkpoint-provider`：输出耗尽时自动
/// 降级到更小候选重试，而非交付半份摘要）。某候选的输出被 max_tokens 截断或
/// 返回空摘要时，降级到下一档更激进的摘要约束重试；全部耗尽则显式失败。
/// 约束强度单调递增；输出预算恒 512（压缩摘要是单轮 32768 预算的显式例外区，
/// AGENTS.md §3，不得借阶梯调大）。
pub(super) const COMPACT_LADDER: [&str; 3] = [
    "你是会话压缩器。把用户给出的对话记录压缩成一份简洁的中文摘要，\
     保留关键事实、结论与未尽事项，不要评论，直接输出摘要正文。",
    "你是会话压缩器。把用户给出的对话记录压缩成一份简短的中文摘要（不超过 600 字），\
     只保留最重要的事实、结论与未尽事项，不要评论，直接输出摘要正文。",
    "你是会话压缩器。把用户给出的对话记录压缩成一份极简的中文摘要（不超过 300 字），\
     只保留继续对话所必需的关键事实，不要评论，直接输出摘要正文。",
];

/// 阶梯决策结果。
#[derive(Debug, PartialEq, Eq)]
pub(super) enum LadderAction {
    /// 摘要可用，落库替换。
    Accept,
    /// 截断或空摘要：降级到第 n 号候选重试。
    Retry(usize),
    /// 全部候选耗尽：显式失败，不把半份摘要写进历史。
    Exhausted,
}

/// 阶梯决策（纯函数，可独立于 IO 测试）：截断或空摘要 → 降级重试；
/// 超出最后一档 → 显式耗尽。
pub(super) fn ladder_action(truncated: bool, empty: bool, attempt: usize) -> LadderAction {
    if !truncated && !empty {
        return LadderAction::Accept;
    }
    if attempt + 1 < COMPACT_LADDER.len() {
        LadderAction::Retry(attempt + 1)
    } else {
        LadderAction::Exhausted
    }
}

/// 收集一次压缩尝试：返回（摘要正文，是否被 max_tokens 截断）。
/// 截断信号是 `FinishReason("length")`；其余结束原因与正常 `Done` 都算完整。
pub(super) async fn collect_summary(
    rx: &mut mpsc::Receiver<Result<provider::Delta>>,
    cancel_rx: &mut tokio::sync::watch::Receiver<bool>,
) -> Result<(String, bool)> {
    let mut summary = String::new();
    let mut truncated = false;
    while let Some(item) = tokio::select! {
        item = rx.recv() => item,
        _ = cancel_rx.changed() => return Err(anyhow!("已停止：压缩未完成")),
    } {
        match item {
            Ok(provider::Delta::Content { text }) => summary.push_str(&text),
            Ok(provider::Delta::FinishReason { reason }) => truncated = reason == "length",
            Ok(provider::Delta::Reasoning { .. }) => {}
            Ok(provider::Delta::Done) => break,
            Ok(_) => {}
            Err(e) => return Err(anyhow!("压缩失败（模型调用）：{e}")),
        }
    }
    Ok((summary, truncated))
}

/// /compact：把现有历史交给当前模型总结，然后整段替换为一条摘要消息。
///
/// `fallback_endpoint_id`：会话自身没绑定端点（`provider_ref` 为空）时兜底用的端点 id。
/// 编排 worker 的会话刻意不绑 `provider_ref`（端点以参数传入 `run_turn`，不落库），
/// 但轮前压缩闸门 [`guard_turn`](crate::endpoint::context_guard::guard_turn) 复用本函数时
/// 手里握着端点——不传兜底就会报「会话未绑定端点」，worker 的自动压缩永远失败。
pub(crate) async fn run_compact(
    runtime: &crate::agent::AgentRuntime,
    sess: &SessionRow,
    cancel_rx: &mut tokio::sync::watch::Receiver<bool>,
    fallback_endpoint_id: Option<&str>,
) -> Result<String> {
    let session_id = sess.id.clone();
    // 旧摘要没有逐句授权，知识会话在本地按本轮边界收缩，不把原文交给摘要模型。
    if crate::knowledge::delivery::compact(&runtime.store, &session_id)? {
        runtime.window.clear(&session_id);
        return Ok("已按知识授权隔离历史，下一轮将重新核验知识。本地原文保留。".into());
    }
    let history = runtime.store.list_messages(&session_id, None)?;
    if history.len() < 2 {
        return Ok("消息太少，无需压缩。".into());
    }

    let endpoint_id = sess
        .provider_ref
        .clone()
        .or_else(|| fallback_endpoint_id.map(str::to_string))
        .ok_or_else(|| anyhow!("会话未绑定端点，无法调用模型做压缩"))?;
    let endpoint = runtime.models.get(&endpoint_id)?;
    let model = sess.model.clone().unwrap_or_else(|| "default".to_string());
    let api_key = runtime.models.api_key(&endpoint)?;
    // /compact 同样会命中模板的 reasoning_effort 白名单检查，需走同一套归一化
    let profile = runtime
        .profile(&endpoint_id, &model, &endpoint.base_url, api_key.as_deref())
        .await;
    let ov = SessionOverride::load(&runtime.store, &session_id);

    // transcript 与 build_messages 同口径（v26）：排除 kind='intent' 投影（界面投影
    // 不是对话事实，进摘要会反复回灌）；assistant 的 tool_calls 补一行工具调用摘要，
    // 否则「做过什么操作」这一维在摘要里丢失，只剩工具结果文本。
    // role 过滤与 build_messages 一致：只有 user / assistant / tool 是对话事实。
    let mut transcript = String::new();
    for m in &history {
        if !matches!(m.role.as_str(), "user" | "assistant" | "tool") || m.kind == "intent" {
            continue;
        }
        transcript.push_str(&format!("{}: {}\n", m.role, m.content));
        if m.role == "assistant" {
            if let Some(calls) = m
                .tool_json
                .as_ref()
                .and_then(|tj| tj.get("toolCalls"))
                .and_then(|v| v.as_array())
            {
                let names: Vec<&str> = calls
                    .iter()
                    .filter_map(|c| c.get("name").and_then(|v| v.as_str()))
                    .collect();
                if !names.is_empty() {
                    transcript.push_str(&format!("[调用工具: {}]\n", names.join(", ")));
                }
            }
        }
    }
    // 候选阶梯循环（B4）：截断 / 空摘要不是失败，降级重试；模型调用错误与取消
    // 是硬失败，立即退出不重试（重试只针对「输出预算耗尽」这一种失败）。
    let mut attempt = 0usize;
    loop {
        let req = provider::ChatRequest {
            model: model.clone(),
            messages: vec![
                provider::ChatMessage {
                    role: "system".into(),
                    content: COMPACT_LADDER[attempt].into(),
                    ..Default::default()
                },
                provider::ChatMessage {
                    role: "user".into(),
                    content: format!("请压缩以下对话：\n{transcript}"),
                    ..Default::default()
                },
            ],
            max_tokens: 512,
            temperature: Some(0.2),
            reasoning_effort: ov.reasoning_effort.clone(),
            tools: None,
            profile,
        };

        let mut rx = provider::stream_chat(&endpoint.base_url, api_key.as_deref(), &req).await?;
        let (summary, truncated) = collect_summary(&mut rx, cancel_rx).await?;
        let empty = summary.trim().is_empty();
        match ladder_action(truncated, empty, attempt) {
            LadderAction::Accept => {
                let (old_n, summary_chars) = runtime
                    .store
                    .replace_with_summary(&session_id, summary.trim())?;
                // 窗口终点（B2）：历史已整段重写，清除工具窗口冻结，下一轮重新规划工具集。
                runtime.window.clear(&session_id);
                let ladder_note = if attempt == 0 {
                    String::new()
                } else {
                    format!("（阶梯降级至候选 {} 重试）", attempt + 1)
                };
                return Ok(format!(
                    "已压缩：原 {old_n} 条消息 → 1 条摘要（{summary_chars} 字）{ladder_note}。后续对话将基于摘要继续。"
                ));
            }
            LadderAction::Retry(next) => {
                log::warn!(
                    "压缩候选 {attempt} 输出截断={truncated} 空={empty}，降级到候选 {next} 重试"
                );
                attempt = next;
            }
            LadderAction::Exhausted => {
                bail!(
                    "压缩失败：{} 个压缩候选全部被截断或返回空，拒绝把半份摘要写进历史",
                    COMPACT_LADDER.len()
                );
            }
        }
    }
}
