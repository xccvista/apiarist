//! 上下文占用度量与轮前自动压缩闸门。
//!
//! 为什么不能是固定值：`AppConfig::max_context_messages` 只管「保留多少条消息」，
//! 而决定服务端收不收下这次请求的是 **token 数 ÷ 模型上下文窗口**。同样「最近 40 条」，
//! 在 8K 模型上早就越界、在 256K 模型上连零头都用不完。所以触发判定落在**百分比**上，
//! 分母取该端点模型的上下文窗口。
//!
//! 但百分比单独用不够：阈值再低也要给「本轮输出 + 一次工具结果」留出绝对量，
//! 所以触发线 = 窗口 − max(窗口×剩余百分比, [`MIN_RESERVE`])，两条规则谁更早算谁（见
//! [`trigger_line`]）。
//!
//! 窗口来源（优先级从高到低，均**按端点**隔离，多端点混用不互相污染）：
//! 1. apiarist.toml 的 `context_window`（`App::window_overrides`）；
//! 2. `{root}/props` 的 `default_generation_settings.n_ctx`（llama.cpp / Strata 系自述端点，
//!    与工具契约探测同一个端点）；
//! 3. [`FALLBACK_WINDOW`] 兜底。
//!
//! 每端点每进程只探测一次并连来源一起缓存（重启重新探测），避免每轮多一次 HTTP。
//!
//! 占用口径：优先用上一轮 provider 回报的 `usage.prompt_tokens`——那是**上一次实际发出去
//! 的请求体**大小，精确值；再加该条之后新增消息的估算。库里没有任何 usage 时整体估算。
//! 没有分词器，估算是启发式（CJK 1 字 ≈ 1 token、其余 4 字符 ≈ 1 token、每条消息 +4 结构
//! 开销），来源如实标 `估算`，不把估算伪装成精确值。
//!
//! 触发动作（一期裁定）：轮前超阈值就**自动压缩并继续本轮**，压缩失败/被停止只记日志、
//! 照常发起请求——宁可让服务端的「上下文超长」错误暴露出来，也不丢用户刚输入的话。

use anyhow::Result;
use serde_json::Value;

use crate::state::{EndpointRow, MessageRow, SessionRow, Store};

use super::command::run_compact;
use super::system_note::record_system_note;
use super::App;

mod window;

pub(crate) use window::*;

/// 一次占用测量结果。`percent` 向下取整（宁可少报也不虚高）。
pub(crate) struct Occupancy {
    pub(crate) used_tokens: usize,
    pub(crate) window: u32,
    pub(crate) percent: usize,
    /// `用量回报` = provider 的 usage.prompt_tokens；`估算` = 字符启发式。
    pub(crate) source: &'static str,
}

/// 测量当前会话（外加尚未落库的 `pending` 输入）对模型窗口的占用。
///
/// 口径与 `context::build_messages` 对齐：只算会进模型上下文的角色，排除 `kind='intent'`
/// 投影——否则界面上多一条投影就会把占用算高，判定就不可信了。
///
/// `model` 是当前会话绑定的模型名：精确基线（usage.prompt_tokens）仅在
/// 「上一条 assistant 的 usage 模型标签 == 当前模型」时可用（v26），
/// 切换模型后自动退回启发式估算，避免拿旧分词器的数字比新窗口。
pub(crate) fn measure(
    store: &Store,
    session_id: &str,
    window: u32,
    model: &str,
    pending: &str,
) -> Result<Occupancy> {
    let all = crate::knowledge::delivery::history(store, session_id)?;
    let kept: Vec<&MessageRow> = all
        .iter()
        .filter(|m| matches!(m.role.as_str(), "user" | "assistant" | "tool") && m.kind != "intent")
        .collect();

    // 精确基线要求 usage 的模型标签与当前模型一致（v26）：分词器随模型变，
    // 切换模型后旧标签的 prompt_tokens 不可比。标签由 persist_assistant_row 写入；
    // 无标签（历史存量 / worker 路径）按不可信处理，与旧行为一致地退回估算。
    let base = kept
        .iter()
        .rposition(|m| m.role == "assistant")
        .and_then(|i| {
            let usage = kept[i].usage.as_ref()?;
            let tagged_model = usage.get("__model").and_then(Value::as_str)?;
            if tagged_model != model {
                return None;
            }
            prompt_tokens(Some(usage)).map(|exact| {
                let tail: usize = kept[i + 1..].iter().map(|m| row_tokens(m)).sum();
                (exact + tail, "用量回报")
            })
        });
    let (mut used, source) = match base {
        Some(v) => v,
        None => (kept.iter().map(|m| row_tokens(m)).sum::<usize>(), "估算"),
    };
    used += estimate_tokens(pending);
    let window = window.max(1) as usize;
    Ok(Occupancy {
        used_tokens: used,
        window: window as u32,
        percent: used * 100 / window,
        source,
    })
}

/// 触发线之下的绝对预留下限。百分比阈值在大窗口上会算出很小的预留
/// （256K 窗口 × 5% = 13K 看着很宽裕，但 8K 窗口 × 5% 只剩 409 token，
/// 连一轮工具输出都放不下），所以再宽裕的阈值也要留出这个绝对量。
pub(crate) const MIN_RESERVE: u32 = 4096;

/// 压缩触发线（token 数）：窗口减去预留。
///
/// 预留取「百分比剩余」与「绝对下限」中**更大**的那个，也就是两条规则里更早触发的那条。
/// 绝对下限不会吃掉超过窗口一半——窗口本身比下限时（`MIN_WINDOW` 到 8K 之间）按一半算。
pub(crate) fn trigger_line(window: u32, threshold_pct: u8) -> usize {
    let th = u8::clamp(threshold_pct, 1, 100) as usize;
    let window = (window as usize).max(1);
    let pct_reserve = window * (100 - th) / 100;
    let floor = (MIN_RESERVE as usize).min(window / 2);
    window - pct_reserve.max(floor)
}

/// 占用是否已到压缩阈值。用整数比较，避免浮点与「刚好整除」的边界抖动。
pub(crate) fn exceeds(occ: &Occupancy, threshold_pct: u8) -> bool {
    occ.used_tokens >= trigger_line(occ.window, threshold_pct)
}

/// 准入失败时的本地尺寸诊断文案（B3，对齐 mcode 显式准入失败语义：显式报错 +
/// 尺寸诊断）。占用可能是启发式估算——来源如实标注，不把估算伪装成精确值。
pub(crate) fn admission_note(used: usize, window: u32, percent: usize, source: &str) -> String {
    format!(
        "[准入诊断] 本地占用 {used}/{window} token（{percent}%，来源：{source}）；\
         经超窗降级（裁工具输出 → 压缩）后仍被服务端判超窗。建议 /clear 清理历史或新开会话。"
    )
}

/// 准入失败时的本地尺寸诊断（B3）：量当前占用并拼成诊断文案。
/// 诊断自身出错不掩盖原始超窗错误——退化为一句通用提示。
pub(crate) async fn admission_diagnostic(
    runtime: &crate::agent::AgentRuntime,
    sess: &SessionRow,
    endpoint: &EndpointRow,
    api_key: Option<&str>,
) -> String {
    let model = sess.model.as_deref().unwrap_or("default");
    let (window, _) = resolve_window(
        runtime,
        &endpoint.id,
        Some(model),
        &endpoint.base_url,
        api_key,
    )
    .await;
    match measure(&runtime.store, &sess.id, window, model, "") {
        Ok(occ) => admission_note(occ.used_tokens, occ.window, occ.percent, occ.source),
        Err(e) => format!("[准入诊断] 本地占用测量失败（{e}）；请求经降级后仍被服务端判超窗。"),
    }
}

/// 轮前闸门：占用到阈值就先压缩历史，再照常发起本轮。
///
/// 必须在**用户消息落库之前**调用——压缩会整段替换历史，先落库就等于把本轮输入压掉。
pub(crate) async fn guard_turn(
    runtime: &crate::agent::AgentRuntime,
    sess: &SessionRow,
    pending: &str,
    endpoint: &EndpointRow,
    api_key: Option<&str>,
    // 自动压缩触发阈值（占窗口百分比）。显式传入而非从 `App.config` 取：
    // 编排 worker 复用这条闸门时手里没有 `App`。
    threshold_pct: u8,
    cancel_rx: &mut tokio::sync::watch::Receiver<bool>,
) -> Result<()> {
    let threshold = u8::clamp(threshold_pct, 1, 100);
    let (window, wsource) = resolve_window(
        runtime,
        &endpoint.id,
        sess.model.as_deref(),
        &endpoint.base_url,
        api_key,
    )
    .await;
    let model = sess.model.as_deref().unwrap_or("default");
    let occ = measure(&runtime.store, &sess.id, window, model, pending)?;
    if !exceeds(&occ, threshold) {
        return Ok(());
    }
    // 压不出东西就别白跑一次模型调用（与 run_compact 内部的「消息太少」同口径）。
    if runtime.store.list_messages(&sess.id, None)?.len() < 2 {
        return Ok(());
    }
    log::info!(
        "会话 {} 上下文占用 {}/{}（{}%，来源 {}，窗口来源 {}）≥ 阈值 {threshold}%，自动压缩",
        sess.id,
        occ.used_tokens,
        occ.window,
        occ.percent,
        occ.source,
        wsource
    );
    match run_compact(runtime, sess, cancel_rx, Some(&endpoint.id)).await {
        Ok(note) => {
            // 与手动 /compact 一样留一条可见说明（`kind='system'`），否则用户只会
            // 发现历史凭空变短了。
            record_system_note(
                &runtime.store,
                &sess.id,
                &format!(
                    "[系统] 上下文已用 {}%（{}/{}），已自动压缩。{note}",
                    occ.percent, occ.used_tokens, occ.window
                ),
            );
        }
        // 压缩失败/被停止都不阻断本轮：丢用户输入比撞一次超长报错更糟。
        Err(e) => log::warn!("自动压缩未完成，本轮按原历史继续: {e}"),
    }
    Ok(())
}

/// provider 回报里的提示词占用（OpenAI 兼容 `usage.prompt_tokens`）；缺字段即 None。
fn prompt_tokens(usage: Option<&Value>) -> Option<usize> {
    usage?
        .get("prompt_tokens")
        .and_then(Value::as_u64)
        .and_then(|v| usize::try_from(v).ok())
}

/// 一条消息进上下文大约会占多少 token（含工具调用 JSON 与每条的结构开销）。
fn row_tokens(m: &MessageRow) -> usize {
    let mut n = estimate_tokens(&m.content) + 4;
    if let Some(t) = &m.tool_json {
        n += estimate_tokens(&t.to_string());
    }
    n
}

/// 无分词器时的 token 估算：CJK 与全角 1 字 ≈ 1 token，其余 4 字符 ≈ 1 token。
pub(crate) fn estimate_tokens(text: &str) -> usize {
    let mut wide = 0usize;
    let mut other = 0usize;
    for ch in text.chars() {
        if is_wide(ch) {
            wide += 1;
        } else {
            other += 1;
        }
    }
    wide + other.div_ceil(4)
}

/// 是否按「一字一 token」计：中日韩汉字假名、全角标点、谚文与补充平面汉字区。
fn is_wide(ch: char) -> bool {
    let c = ch as u32;
    (0x1100..=0x115F).contains(&c)
        || (0x2E80..=0x9FFF).contains(&c)
        || (0xA960..=0xA97F).contains(&c)
        || (0xAC00..=0xD7A3).contains(&c)
        || (0xF900..=0xFAFF).contains(&c)
        || (0xFE30..=0xFE4F).contains(&c)
        || (0xFF00..=0xFF60).contains(&c)
        || (0xFFE0..=0xFFE6).contains(&c)
        || (0x20000..=0x3FFFD).contains(&c)
}

/// 阈值夹紧到 `1..=100`：高侧写歪（如 200）不至于永不压缩，低侧写 0 也不至于把空会话算成越线。
/// 主会话的压缩阈值：从进程配置取。编排 worker 不复用这个函数——它把阈值当
/// [`guard_turn`] 的显式参数传，因为 worker 手里没有 `App`。
pub(crate) fn effective_threshold(app: &App) -> u8 {
    u8::clamp(app.config.compact_threshold_pct, 1, 100)
}

#[cfg(test)]
mod tests;
