//! worker：把任务卡翻译成一轮执行请求。
//!
//! 执行循环（重建上下文 → 流式调用 → 收集 → 落库 → 工具批 → 判停）在
//! [`crate::agent::run_turn`]，主会话与 worker **共用同一份**。本文件只做 worker
//! 特有的三件事：组装任务卡、填策略参数、把 [`Completion`] 翻译回去。
//!
//! # 差异全部在策略参数里，循环体内没有 `if worker`
//!
//! - 免审批（`audit_only`）：无人值守时审批卡没人应答，挂满 300s 只烧预算；
//!   对价是每次工具调用落 `orch.worker.tool` 审计（D1）；
//! - 禁用集：不给 `orch_create`（决策 2，DAG 由编排者创建）与
//!   `worktree_request_merge`（ADR 0019 D6，合并须人工批准）；
//! - 无 UI 帧：`out_tx` 是接收端已 drop 的一次性通道，发帧即「对端消失」，
//!   本就不阻断执行——所以这里不需要一个开关，只需要一条死通道。
//!
//! # 刻意不再自持的东西
//!
//! 旧实现在这里另有一份收集器副本与两个整轮超时（总预算 600s、单次调用 120s），
//! 现在都删了。120s 掐死过合法生成：本机端点写 120 行 Rust 实测 210s / 28599 tokens，
//! 其中 94% 是思考——超时掐掉的是正在干活的模型。判活要看「有没有输出」而不是
//! 「有没有跑完」，那条判定（Stall / Empty / Looping）是下一步的事。
//!
//! 另外三处随共用而消失的 worker 私有行为，都是有意的：
//!
//! - 单条工具结果 16K 截断：改由工具层超限归档收口（`tools::archive`，24K 上限 +
//!   首尾预览 + 归档路径）+ 条数预算 + 自动压缩兜底，不再有一层私有裁剪；
//! - 轮次用尽后额外补一轮「无工具收尾」：`run_turn` 到顶就停，交付正文取最后一条
//!   非空正文（[`crate::agent::TurnOutcome::final_text`]），不会因为末轮只有工具调用
//!   就把已完成的执行判成失败；
//! - 会话历史落库失败静默吞掉：现在上抛。历史就是 worker 的上下文来源，
//!   写不进去等于下一轮失忆，继续跑只会烧预算。

use crate::agent::policy::{TurnPolicy, TurnRequest, TurnSampling};
use crate::agent::run_turn;
use crate::state::{EndpointRow, ScopeRow, SessionRow, TaskRow};
use anyhow::Result;
use serde_json::Value;
use std::path::PathBuf;
use tokio::sync::mpsc;

use super::{collect_upstream_context, task_card, Completion, LlmWorker};
use tool_run::{completion_evidence, ensure_session_dir, WORKER_TOOL_DENY};

#[cfg(test)]
mod tests;
mod tool_run;

/// 工具循环轮次上限（基线）。实际预算经 [`round_budget`] 按卡片规模自适应，
/// 封顶 [`MAX_ROUNDS_CAP`]。
const MAX_ROUNDS: usize = 8;
/// 自适应轮次预算的上限（2026-12-09 用户裁定：24 → 40；2026-12-12 用户裁定：
/// 40 → 500——委派任务经常因撞限额而失败，硬上限不该把已完成的活清零）。
const MAX_ROUNDS_CAP: usize = 500;
/// 每轮输出预算：32K 是本地模型单轮输出的甜点（含思考链），不得调低。
///
/// 2026-12-09 用户裁定：32K 包含思考链，超过这个大小输出质量下降；预算用不完
/// 没有代价，真正有害的是更小的预算截断输出——MC3 实测收尾轮 reasoning 吃满
/// 8192/8192 被截断，三次「继续」续跑同死，交付声明缺失被语义核对判 failed。
/// 教训已固化进 AGENTS.md §3，全仓单轮输出预算一律不得低于本值。
/// （前史：同日先从 1400 上调到 8192——1400 连「思考 + 一次大文件写入」都装不下，
/// 实测 arguments 被掐断在半途、`truncated_tool_calls` 整轮作废后仍装不下。）
const MAX_TOKENS: u32 = 32768;
/// 上下文保留条数上限：与主会话 `AppConfig` 默认值同口径。worker 手里没有 `App`，
/// 显式写死比让它去借一份进程配置更诚实。
const MAX_CONTEXT_MESSAGES: i64 = 40;
/// 自动压缩触发阈值（占模型窗口的百分比）：同 [`MAX_CONTEXT_MESSAGES`] 的理由。
const COMPACT_THRESHOLD_PCT: u8 = 80;
/// 被 `max_tokens` 截断后的自动续跑次数上限。
///
/// 裁定（2026-12-08 用户）：worker 还能继续就发「继续」，**不要强制终止再重派**
/// ——重派会让它重读一遍上下文、进度对不上。
///
/// 次数沿革：初版 3（「同一件事说不完三遍」的极限）→ 2026-12-12 用户裁定放宽到
/// 30——委派任务经常因撞限额失败，3 次不够把一份需要分多段写完的交付拼完；
/// 真正的护栏仍是活性判定（空转由 [`crate::agent::liveness`] 拦），不是这个计数。
/// 卡太大该拆细的告诫不变，见内置编排 skill 的「任务粒度」段。
///
/// 续跑**只放在 worker 适配层**：主会话被截断该由用户决定要不要接着说，
/// 内核替用户决定「自动再问一遍」是越权。
const MAX_CONTINUES: usize = 30;
/// 续跑时替用户说的那句话（A8：携带停轮原因与续读指引）。落库成 user 消息，
/// 账本上能看出「这是内核催的」。只说「继续。」模型不知道上一轮停在哪儿，
/// 容易复读已输出内容或从头再来，白烧输出预算与轮次。
const CONTINUE_TEXT: &str = "上一条回复因单轮输出预算（max_tokens）用尽而被截断。请从截断处继续：不要重复已输出的内容，也不要重新开始。";
/// 空响应（无正文、无工具调用、无 usage——实测的瞬时模型抖动）后的续跑话术：
/// 与 [`CONTINUE_TEXT`] 一样交代上一轮发生了什么，模型才有机会换条路而不是原样再空一次。
const EMPTY_CONTINUE_TEXT: &str =
    "上一轮没有返回任何内容（无正文、无工具调用）。请继续完成任务，直接把交付写出来。";

/// 轮次预算按卡片规模自适应：`min(CAP, BASE + len(files_allow) + len(selfcheck))`。
///
/// 基线 8 轮曾连续三次被烧穿、都在收尾轮之前被 `tool_limit` 掐死：MC5 的探索轮、
/// T3 的自检轮、T2-SEARCH 的写盘轮（取证见台账 §11）。裁定公式从
/// [`TaskRow::description`] 的卡 JSON 取两个计数：要改的文件越多、自检项越多，
/// 需要的轮数越多。非卡 JSON（人写的自由文本）、字段缺失或类型不对一律回退基线——
/// 预算是上限不是承诺，拿不准时宁可少给。
fn round_budget(description: Option<&str>) -> usize {
    let Some(text) = description.map(str::trim).filter(|t| !t.is_empty()) else {
        return MAX_ROUNDS;
    };
    let Ok(Value::Object(card)) = serde_json::from_str::<Value>(text) else {
        return MAX_ROUNDS;
    };
    let count = |key: &str| card.get(key).and_then(Value::as_array).map_or(0, Vec::len);
    (MAX_ROUNDS + count("files_allow") + count("selfcheck")).min(MAX_ROUNDS_CAP)
}

/// 交付完整性的前置分类：正文或文件有一非空即有交付（None）；皆空才按停轮
/// 原因拆成可诊断的三类（Some(原因)）。别让笼统文案把诊断带偏——r6 实测
/// tool_limit 被误读成「模型故障」，多花了一轮排查。
fn empty_delivery_reason(
    last_stop: &str,
    delivered_empty: bool,
    files_empty: bool,
) -> Option<&'static str> {
    if !delivered_empty || !files_empty {
        return None;
    }
    Some(match last_stop {
        "tool_limit" => "轮次预算耗尽，模型仍在调用工具、未写出交付文件",
        "empty" => "模型返回空响应（无正文、无工具调用），续跑后仍为空",
        _ => "模型未产出任何正文或交付文件",
    })
}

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
    let upstream = collect_upstream_context(&rt.store, task);
    let ledger = super::ledger::collect_ledger(&rt.store, &task.scope_id);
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
    let files = completion_evidence(scope, &working_dir).await;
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
