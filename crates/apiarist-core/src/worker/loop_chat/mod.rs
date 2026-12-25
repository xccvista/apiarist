//! worker：把任务卡翻译成一轮执行请求。
//!
//! 执行循环（重建上下文 → 流式调用 → 收集 → 落库 → 工具批 → 判停）在
//! [`crate::agent::run_turn`]，主会话与 worker **共用同一份**。本文件只做 worker
//! 特有的三件事：组装任务卡、填策略参数、把 [`Completion`] 翻译回去。
//!
//! 差异均在策略参数里。无人值守按 audit_only 记录审计，禁用二次编排与合并请求，
//! 不持有 UI 通道。工具归档、空转判定、上下文预算和发送前复检由共享循环负责。
//! 不设整轮超时，允许思考和大段输出。受管任务只带自己的卡片及用户授权的投影。
//! 工具交付文件或非空正文均可作为交付，空交付按停轮原因报告。

use crate::agent::policy::{TurnPolicy, TurnRequest, TurnSampling};
use crate::agent::run_turn;
use crate::state::{EndpointRow, ScopeRow, SessionRow, TaskRow};
use anyhow::Result;
use serde_json::Value;
use std::path::PathBuf;
use tokio::sync::mpsc;

use super::{collect_upstream_context, task_card, Completion, LlmWorker};
use tool_run::{completion_evidence, ensure_session_dir, WORKER_TOOL_DENY};

mod limits;
#[cfg(test)]
mod tests;
mod tool_run;

use limits::{
    empty_delivery_reason, mark_tool_limit_partial, round_budget, COMPACT_THRESHOLD_PCT,
    CONTINUE_TEXT, EMPTY_CONTINUE_TEXT, MAX_CONTEXT_MESSAGES, MAX_CONTINUES, MAX_TOKENS,
    SUMMARY_CONTINUE_TEXT,
};

/// 在 worker 子会话中执行任务：一轮 agent → 交付正文。返回与单次补全一致的
/// [`Completion`]，上层（`impl_backend`）据此构造 TaskResult。
pub(super) async fn run(
    worker: &LlmWorker,
    task: &TaskRow,
    scope: &ScopeRow,
    session: &SessionRow,
    ep: &EndpointRow,
    model: &str,
) -> Result<Completion> {
    // 取消句柄接线（v26）：`orch_cancel` / scope 停止置位后，循环在轮边界与
    // 工具执行内感知取消并提前收尾；任何出口（含错误路径）都必须注销。
    // task id 与会话 id 双键登记：工具面只有 task id，循环里两个都有。
    let mut cancel_rx = super::register(&task.id, &session.id);
    let outcome = run_inner(worker, task, scope, session, ep, model, &mut cancel_rx).await;
    super::unregister(&task.id, &session.id);
    outcome
}

async fn run_inner(
    worker: &LlmWorker,
    task: &TaskRow,
    scope: &ScopeRow,
    session: &SessionRow,
    ep: &EndpointRow,
    model: &str,
    cancel_rx: &mut tokio::sync::watch::Receiver<bool>,
) -> Result<Completion> {
    let rt = &worker.rt;
    let api_key = rt.models.api_key(ep)?;
    // 能力档位探测（显式配置 → 缓存 → 2s 超时探测）：决定思考强度与 max_tokens 下限，
    // 视觉能力复用同一次 `/props`。与主会话共用同一张缓存表，不再每次任务重探。
    // 带模型名探测：radiance 等多模型网关不带 model 会 400，探测会静默降级。
    let caps = rt
        .caps(&ep.id, model, &ep.base_url, api_key.as_deref())
        .await;

    // 会话工作目录：`run_turn` 从 `session.working_dir` 取，所以这里要把它同步进
    // 手里的副本——否则新分配的目录只落在库里，本轮工具仍按空路径解析。
    let mut session = session.clone();
    let working_dir = ensure_session_dir(&rt.store, &session)?;
    session.working_dir = Some(working_dir.to_string_lossy().to_string());

    // 任务卡：人设 + 角色要求（D5）+ 环境边界与上游结果（v26）。
    let project_root = rt
        .store
        .get_project(&task.project_id)
        .ok()
        .flatten()
        .and_then(|p| p.root_dir)
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from);
    let inherited =
        crate::knowledge::delivery::scope::inherit(&rt.store, task, &session.id, ep, model)?;
    // 上游声明和账本没有可复检的逐句出处，受管任务只带自身卡片。
    let (upstream, ledger) = if inherited.is_some() {
        (String::new(), String::new())
    } else {
        (
            collect_upstream_context(&rt.store, task),
            super::ledger::collect_ledger(&rt.store, &task.scope_id),
        )
    };
    let ctx = super::ExecContext {
        project_root: project_root.as_deref(),
        work_dir: Some(&working_dir),
        upstream: &upstream,
        ledger: &ledger,
    };
    let role_prompt = worker.role_prompt_for(task);
    // obscura 工具摘要与主会话同口径：注册表在场即收集，缺省注入空串原样。
    let obscura_tools = crate::browser::tool_summary::obscura_tool_names(&rt.mcp.definitions());
    let system_prompt =
        super::exec_system(task, scope, role_prompt.as_deref(), &ctx, &obscura_tools);

    // 用户消息先落库：会话账本要能看到「派它去干什么」，模型调用失败也不丢。
    // 落库失败上抛——会话历史就是 worker 的上下文来源，写不进去等于下一轮失忆。
    // 它与 system 里的任务卡是同一份文本：system 那份保证长任务跑久了任务定义不出窗，
    // 这份保证账本完整。重复的只有首轮，代价可忽略。
    let message_id =
        rt.store
            .add_message(&session.id, "user", &task_card(task, scope, &ctx), None)?;

    // 无 UI 消费者：一次性通道且立即 drop 接收端——工具发帧即「对端消失」。
    let (out_tx, out_rx) = mpsc::channel::<String>(8);
    drop(out_rx);

    // 被输出预算截断就替它说一声「继续」，接着上一次的半截往下写。拼接不加连接符：
    // 后半段本就是前半截的续文，中间塞空行反而把交付正文改形了。
    let mut delivered = String::new();
    let mut usage = Value::Null;
    // 上一轮的停轮原因：决定续跑话术，也用于收尾时把「空交付」拆成可诊断的三类。
    let mut last_stop = String::new();
    for attempt in 0..=MAX_CONTINUES {
        if attempt > 0 {
            let cont = if last_stop == "empty" {
                EMPTY_CONTINUE_TEXT
            } else {
                CONTINUE_TEXT
            };
            rt.store.add_message(&session.id, "user", cont, None)?;
        }
        // 续跑发起的是「同一个任务的下半程」：端点、模型、system、采样、策略、
        // 审计归属全部不变，会话里只多了一条「继续」。
        let req = TurnRequest {
            binding_revision: inherited.filter(|r| *r > 0).map(|revision| {
                crate::knowledge::delivery::BindingAtTurn {
                    revision,
                    message_id,
                }
            }),
            session_id: &session.id,
            session: &session,
            endpoint: ep,
            api_key: api_key.as_deref(),
            model,
            system_prompt: &system_prompt,
            caps,
            sampling: TurnSampling {
                temperature: Some(0.2),
                max_tokens: MAX_TOKENS,
                reasoning_effort: caps.profile.default_effort().map(String::from),
                max_context_messages: MAX_CONTEXT_MESSAGES,
                compact_threshold_pct: COMPACT_THRESHOLD_PCT,
            },
            policy: TurnPolicy {
                audit_only: true,
                deny_tools: &WORKER_TOOL_DENY,
                out_tx: &out_tx,
                orch_task_id: Some(&task.id),
                orch_scope_id: Some(&task.scope_id),
                max_rounds: round_budget(task.description.as_deref()),
                tools_enabled: true,
            },
        };
        let out = match run_turn(rt, req, cancel_rx).await {
            Ok(out) => out,
            // 模型端错误（模板拒绝 / 上游 5xx 等）不把已落盘的文件清零：先收
            // 证据，有文件即按部分交付交语义核对裁定真伪；零产出才上抛。
            // 取消不走这里——run_turn 对取消返回 Ok + stop_reason=cancelled。
            Err(e) => {
                let files = completion_evidence(scope, &working_dir).await;
                if files.is_empty() {
                    return Err(e);
                }
                log::warn!(
                    "worker 任务 {} 因模型端错误提前终止，保留 {} 个已交付文件作部分交付：{e}",
                    task.id,
                    files.len()
                );
                return Ok(Completion {
                    text: format!("[worker 因模型端错误提前终止，以下为部分交付] {e}"),
                    usage,
                    files,
                    model: model.to_string(),
                    endpoint: ep.id.clone(),
                });
            }
        };
        if let Some(u) = out.usage {
            usage = u;
        }
        delivered.push_str(&out.final_text);
        last_stop = out.stop_reason.clone();
        // 「输出预算用尽」与「空响应」才续跑：前者是没说完，后者是瞬时抖动没开口，
        // 都属于「模型没把想说的说完」；取消、循环输出、正常收尾都不是续跑的理由。
        let continuable = out.stop_reason == "max_tokens" || out.stop_reason == "empty";
        if !continuable || attempt == MAX_CONTINUES {
            break;
        }
    }
    // 撞工具轮次上限的标记必须在收尾摘要续写之前快照：摘要轮会覆写 last_stop。
    let hit_tool_limit = last_stop == "tool_limit";
    let files = completion_evidence(scope, &working_dir).await;
    // 文件已落盘但正文为空（且非取消）：模型全程靠工具干活没写摘要，续写一次收尾
    // 摘要让交付正文不再是空串。只续一次、单轮预算、禁用工具；失败只告警，
    // 已落盘文件不清零，继续走空交付判定。
    if delivered.trim().is_empty() && !files.is_empty() && last_stop != "cancelled" {
        rt.store
            .add_message(&session.id, "user", SUMMARY_CONTINUE_TEXT, None)?;
        let req = TurnRequest {
            binding_revision: inherited.filter(|r| *r > 0).map(|revision| {
                crate::knowledge::delivery::BindingAtTurn {
                    revision,
                    message_id,
                }
            }),
            session_id: &session.id,
            session: &session,
            endpoint: ep,
            api_key: api_key.as_deref(),
            model,
            system_prompt: &system_prompt,
            caps,
            sampling: TurnSampling {
                temperature: Some(0.2),
                max_tokens: MAX_TOKENS,
                reasoning_effort: caps.profile.default_effort().map(String::from),
                max_context_messages: MAX_CONTEXT_MESSAGES,
                compact_threshold_pct: COMPACT_THRESHOLD_PCT,
            },
            policy: TurnPolicy {
                audit_only: true,
                deny_tools: &WORKER_TOOL_DENY,
                out_tx: &out_tx,
                orch_task_id: Some(&task.id),
                orch_scope_id: Some(&task.scope_id),
                max_rounds: 1,
                tools_enabled: false,
            },
        };
        match run_turn(rt, req, cancel_rx).await {
            Ok(out) => {
                if let Some(u) = out.usage {
                    usage = u;
                }
                delivered.push_str(&out.final_text);
                last_stop = out.stop_reason.clone();
            }
            Err(e) => {
                log::warn!(
                    "worker 任务 {} 收尾摘要续写失败，保留 {} 个已交付文件：{e}",
                    task.id,
                    files.len()
                );
            }
        }
    }
    // 用户裁定（2026-12-26）：撞工具轮次上限不再判「无交付」——已有正文/落盘
    // 文件加部分交付标注后进入核对，由核对器按证据裁定完成度。
    if hit_tool_limit {
        return Ok(Completion {
            text: mark_tool_limit_partial(&delivered, files.is_empty()),
            usage,
            files,
            model: model.to_string(),
            endpoint: ep.id.clone(),
        });
    }
    // 靠 tool_calls 干活的模型（写交付文件）可能全程不产出正文——qwen4-35b 实测
    // 8 轮 write_file、assistant 正文 0 字，文件已落盘却被旧的「正文非空」判据判死。
    // 文件即交付物、正文只是摘要：两者有一即放行，皆空才算空交付。
    if let Some(why) = empty_delivery_reason(&last_stop, delivered.is_empty(), files.is_empty()) {
        anyhow::bail!("worker 无交付：{why}");
    }

    Ok(Completion {
        text: delivered,
        usage,
        files,
        model: model.to_string(),
        endpoint: ep.id.clone(),
    })
}
