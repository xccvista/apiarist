//! 一轮 agent 执行的主循环：**主会话与编排 worker 共用的唯一一份**。
//!
//! 策略、采样与会话知识绑定只由适配层传入。共享循环在每次外发时复检，
//! 不将派生内容写回历史。工具与输出通道的差异见 TurnPolicy。
//!
//! # 刻意留在适配层的
//!
//! 主会话的准入 / 斜杠命令 / 意图注入 / 会话自动改名 / `status == "ended"` 守卫，
//! 以及 worker 的任务卡组装与 `Completion → TaskResult` 转换。沉进来就会破坏既有
//! 行为——自动改名会把 worker 会话的 `"worker: "` 前缀在第一轮就冲掉。

use anyhow::{anyhow, Result};
use serde_json::Value;
use std::path::PathBuf;
use tokio::sync::watch;

use crate::context;
use crate::endpoint::{context_guard, overflow, record_system_note};
use crate::mcp::LeaseGuard;
use crate::provider;
use crate::tools;

use super::liveness::LoopWatch;
use super::policy::{tool_allowed, TurnRequest, TurnSampling};
use super::round::{self, collect_round, persist_assistant_row};
use super::runtime::AgentRuntime;
use super::tools::{record_tool_result, run_tool_batch, ToolBatch};

/// 一轮跑完的结论。
pub(crate) struct TurnOutcome {
    /// 判停原因：`end_turn` / `max_tokens` / `empty` / `cancelled` / `tool_limit` /
    /// `looping`。
    pub stop_reason: String,
    /// 最后一条非空正文（跨轮）。主会话不下发它（正文靠流式帧送达视图），
    /// 编排 worker 拿它当交付正文——所以它是「最后一句说了什么」，不是全文拼接。
    pub final_text: String,
    pub usage: Option<Value>,
    /// 本轮全部正文字符数（跨轮累加）。
    pub chars: usize,
    pub reasoning_chars: usize,
    /// 工具循环轮数。
    pub rounds: usize,
}

/// 跑一轮：每轮重建上下文 → 发起流式调用 → 收集 → 落库 → 执行工具批 → 判停。
///
/// 每轮都从库里重建上下文，因为压缩会整段替换历史，旧消息不能接着用。
pub(crate) async fn run_turn(
    rt: &AgentRuntime,
    req: TurnRequest<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<TurnOutcome> {
    // 跨会话写硬边界先算：`sandbox()` 借 `req`，解构会把它移走。
    let sandbox = req.sandbox(rt);
    let TurnRequest {
        binding_revision,
        session_id,
        session,
        endpoint,
        api_key,
        model,
        system_prompt,
        caps,
        sampling,
        policy,
    } = req;
    let TurnSampling {
        temperature,
        max_tokens,
        reasoning_effort,
        max_context_messages,
        compact_threshold_pct,
    } = sampling;

    // 工作目录以库为准：适配层须先确保它已分配并落库（主会话 `ensure_working_dir`、
    // worker `ensure_session_dir` 都做这件事）。
    let working_dir = PathBuf::from(session.working_dir.clone().unwrap_or_default());

    // 能力租约（C1）：装配点登记在租——本轮持当前代际的工具快照跑完，
    // 轮中 reload / 重连推进代际也只对下一轮生效（「本轮所见即本轮所用」）。
    // RAII 句柄 drop 即归还，`?` 提前错误路径同样覆盖（对应 mcode 的 finally）。
    let _lease = LeaseGuard::new(rt.mcp.clone());

    // 工具定义（B2 前缀窗口冻结）：内建全集 + MCP 工具在窗口起点取一次快照，
    // 窗口内字节级不变——会话中途 MCP 增删改不重排工具列表，以尾部系统注记
    // 呈现、下一次压缩后生效（窗口终点）。前缀缓存不因 MCP 抖动失效。
    // 禁用集每轮照常过滤（策略是调用方形态，不是会话状态）；为空时恒等。
    //
    // MCP 延迟披露（B1，ADR 0010 §4A）：MCP 工具超双阈值即整池延迟——
    // 请求里只注入目录 + tool_search / mcp_invoke 两个代理工具，完整 schema
    // 按需检索。形态在窗口起点定格，窗口内不翻转（防前缀缓存击穿）。
    let mut all_defs = tools::definitions();
    if rt.mcp.should_defer() {
        let catalog = tools::mcp_proxy::catalog_text(Some(rt.mcp.as_ref()));
        all_defs.extend(tools::mcp_proxy::definitions());
        if !catalog.is_empty() {
            record_system_note(
                &rt.store,
                session_id,
                &format!("[系统] MCP 工具已延迟披露。目录如下：\n{catalog}"),
            );
        }
    } else {
        all_defs.extend(rt.mcp.definitions());
    }
    let frozen_defs = rt.window.defs_for(session_id, || all_defs.clone());
    if let Some(changes) = rt.window.changes_since_announce(session_id, &all_defs) {
        record_system_note(
            &rt.store,
            session_id,
            &format!(
                "[系统] MCP 工具集已变更（{}）。本窗口沿用冻结的工具集，变更将在压缩后生效。",
                changes.join("、")
            ),
        );
    }
    let tool_defs = if policy.tools_enabled {
        tool_allowed(&frozen_defs, policy.deny_tools)
    } else {
        Vec::new()
    };
    let build = || -> Result<Vec<provider::ChatMessage>> {
        context::build_messages(
            &rt.store,
            session_id,
            max_context_messages,
            system_prompt,
            &working_dir,
            caps,
        )
    };
    let mut total_chars = 0usize;
    let mut total_reasoning = 0usize;
    let mut final_text = String::new();
    let mut last_usage: Option<Value> = None;
    let mut stop_reason = "end_turn".to_string();
    let mut rounds = 0usize;
    let mut loop_watch = LoopWatch::new();

    loop {
        // 轮内闸门：一轮可能连着跑多轮工具循环，工具结果会把上下文越顶越大，
        // 只在轮前查一次不够——等撞上服务端超窗再补救就晚了。
        context_guard::guard_turn(
            rt,
            session,
            "",
            endpoint,
            api_key,
            compact_threshold_pct,
            cancel_rx,
        )
        .await?;
        let chat_req = provider::ChatRequest {
            model: model.to_string(),
            messages: build()?,
            // Qwen3/Strata 默认 xhigh 思考会吃光 1024 预算、导致本轮产不出工具调用
            max_tokens: max_tokens.max(caps.profile.min_max_tokens()),
            temperature,
            reasoning_effort: reasoning_effort.clone(),
            tools: if tool_defs.is_empty() {
                None
            } else {
                Some(tool_defs.clone())
            },
            profile: caps.profile,
        };
        let rx = match overflow::stream(
            rt,
            session,
            endpoint,
            &chat_req,
            &build,
            cancel_rx,
            binding_revision,
        )
        .await
        {
            Ok(rx) => rx,
            Err(e) => {
                record_system_note(&rt.store, session_id, &format!("[系统] 模型调用失败：{e}"));
                return Err(e);
            }
        };

        let round = collect_round(rx, cancel_rx, policy.out_tx, session_id, rounds).await;
        total_chars += round.assistant.chars().count();
        total_reasoning += round.reasoning.chars().count();
        if let Some(u) = &round.usage {
            last_usage = Some(u.clone());
        }
        if !round.assistant.trim().is_empty() {
            final_text = round.assistant.trim().to_string();
        }

        // 截断的 tool_calls 不能落库：`finish=length` 时参数 JSON 可能被掐断在半途
        // （2026-12-09 视觉走查派发实测：write_file 大交付被截断，残缺 arguments
        // 落库后下一轮请求被服务端整单拒绝 400，任务直接烧穿）。这种轮整体作废——
        // 不落 assistant 行、不执行工具，报 `max_tokens` 让适配层走「继续」续跑。
        if round::truncated_tool_calls(&round) {
            record_system_note(
                &rt.store,
                session_id,
                "[系统] 本轮工具调用参数被 max_tokens 截断，已整体作废；请重新发起完整调用。",
            );
            stop_reason = "max_tokens".into();
            break;
        }

        persist_assistant_row(&rt.store, session_id, &round, model)?;

        // 中断（取消/流错误）是更硬的失败：给已发出的调用补结果后退出。
        if let Some(reason) = &round.interrupted {
            // 中断时给已发出的每个调用补一条结果，避免下轮上下文出现悬空 tool_call
            for c in &round.calls {
                record_tool_result(
                    &rt.store,
                    session_id,
                    c,
                    &format!("工具未执行：{reason}"),
                    false,
                )?;
            }
            if reason == "cancelled" {
                stop_reason = "cancelled".into();
                break;
            }
            record_system_note(
                &rt.store,
                session_id,
                &format!("[系统] 模型调用中断：{reason}"),
            );
            return Err(anyhow!("模型调用中断：{reason}"));
        }

        if round.calls.is_empty() {
            // Qwen3 这类长思考模型最常见的「工具循环不启动」原因：思考把
            // max_tokens 吃光，模型还没写到 <tool_call> 就被截断。显式报出来，
            // 避免被误读成「模型没听懂」。
            if round.finish.as_deref() == Some("length") {
                stop_reason = "max_tokens".into();
            } else if round.assistant.trim().is_empty() {
                stop_reason = "empty".into();
            }
            break;
        }

        // 循环输出：连着几轮发出完全相同的 tool_calls。工具结果不会变，模型也从
        // 结果里读不出新信息，再跑下去只是烧预算——停下来，但要把 tool_calls 与
        // tool 消息配对补齐，否则下轮上下文里有悬空调用。
        if let Some(repeats) = loop_watch.observe(&round.calls) {
            for c in &round.calls {
                record_tool_result(
                    &rt.store,
                    session_id,
                    c,
                    "循环输出：与上一轮完全相同的调用，未再执行。",
                    false,
                )?;
            }
            record_system_note(
                &rt.store,
                session_id,
                &format!("[系统] 连续 {repeats} 轮发出完全相同的工具调用，本轮已停止。"),
            );
            stop_reason = "looping".into();
            break;
        }

        let batch = run_tool_batch(
            rt,
            &policy,
            session_id,
            &round.calls,
            cancel_rx,
            &working_dir,
            &sandbox,
        )
        .await?;
        if matches!(batch, ToolBatch::Cancelled) {
            stop_reason = "cancelled".into();
            break;
        }

        rounds += 1;
        if rounds >= policy.max_rounds {
            stop_reason = "tool_limit".into();
            break;
        }
    }

    Ok(TurnOutcome {
        stop_reason,
        final_text,
        usage: last_usage,
        chars: total_chars,
        reasoning_chars: total_reasoning,
        rounds,
    })
}
