//! worker 工具循环的预算、续跑话术与空交付分类（自 `loop_chat/mod.rs` 纯搬移）。
//!
//! 拆出理由：`mod.rs` 只保留执行主流程与轮次循环，避免逼近单文件 300 行门禁。

use serde_json::Value;

/// 工具循环轮次上限（基线）。实际预算经 [`round_budget`] 按卡片规模自适应，
/// 封顶 [`MAX_ROUNDS_CAP`]。
pub(super) const MAX_ROUNDS: usize = 8;
/// 自适应轮次预算的上限（2026-12-09 用户裁定：24 → 40；2026-12-12 用户裁定：
/// 40 → 500——委派任务经常因撞限额而失败，硬上限不该把已完成的活清零）。
pub(super) const MAX_ROUNDS_CAP: usize = 500;
/// 纯文本 description 的轮次加成粒度：每 200 字符 +1 轮。
pub(super) const PLAIN_TEXT_CHARS_PER_ROUND: usize = 200;
/// 纯文本 description 的轮次加成上限：基线 8 + 16 = 24 轮封顶。
pub(super) const PLAIN_TEXT_MAX_BONUS: usize = 16;
/// 每轮输出预算：32K 是本地模型单轮输出的甜点（含思考链），不得调低。
///
/// 2026-12-09 用户裁定：32K 包含思考链，超过这个大小输出质量下降；预算用不完
/// 没有代价，真正有害的是更小的预算截断输出——MC3 实测收尾轮 reasoning 吃满
/// 8192/8192 被截断，三次「继续」续跑同死，交付声明缺失被语义核对判 failed。
/// 教训已固化进 AGENTS.md §3，全仓单轮输出预算一律不得低于本值。
/// （前史：同日先从 1400 上调到 8192——1400 连「思考 + 一次大文件写入」都装不下，
/// 实测 arguments 被掐断在半途、`truncated_tool_calls` 整轮作废后仍装不下。）
pub(super) const MAX_TOKENS: u32 = 32768;
/// 上下文保留条数上限：与主会话 `AppConfig` 默认值同口径。worker 手里没有 `App`，
/// 显式写死比让它去借一份进程配置更诚实。
pub(super) const MAX_CONTEXT_MESSAGES: i64 = 40;
/// 自动压缩触发阈值（占模型窗口的百分比）：同 [`MAX_CONTEXT_MESSAGES`] 的理由。
pub(super) const COMPACT_THRESHOLD_PCT: u8 = 80;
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
pub(super) const MAX_CONTINUES: usize = 30;
/// 续跑时替用户说的那句话（A8：携带停轮原因与续读指引）。落库成 user 消息，
/// 账本上能看出「这是内核催的」。只说「继续。」模型不知道上一轮停在哪儿，
/// 容易复读已输出内容或从头再来，白烧输出预算与轮次。
pub(super) const CONTINUE_TEXT: &str = "上一条回复因单轮输出预算（max_tokens）用尽而被截断。请从截断处继续：不要重复已输出的内容，也不要重新开始。";
/// 空响应（无正文、无工具调用、无 usage——实测的瞬时模型抖动）后的续跑话术：
/// 与 [`CONTINUE_TEXT`] 一样交代上一轮发生了什么，模型才有机会换条路而不是原样再空一次。
pub(super) const EMPTY_CONTINUE_TEXT: &str =
    "上一轮没有返回任何内容（无正文、无工具调用）。请继续完成任务，直接把交付写出来。";
/// 交付文件已落盘但模型没输出最终正文时的收尾续写话术：禁止再调用工具，
/// 要求直接写交付摘要并以 CLAIM 行收尾（避免空 claim 进核对器被误判）。
pub(super) const SUMMARY_CONTINUE_TEXT: &str = "交付文件已经写入交付目录，但你还没有输出最终交付正文。不要再调用任何工具，直接输出交付正文：简要说明完成了什么、如何验证、还有什么未完成；最后另起一行输出：CLAIM: 一句话说明你实际完成了什么。";

/// 轮次预算按卡片规模自适应：`min(CAP, BASE + len(files_allow) + len(selfcheck))`。
///
/// 基线 8 轮曾连续三次被烧穿、都在收尾轮之前被 `tool_limit` 掐死：MC5 的探索轮、
/// T3 的自检轮、T2-SEARCH 的写盘轮（取证见台账 §11）。裁定公式从
/// [`TaskRow::description`] 的卡 JSON 取两个计数：要改的文件越多、自检项越多，
/// 需要的轮数越多。
///
/// 纯文本 description（非 JSON）不再一律回退基线，而是按字符数给额度：每
/// [`PLAIN_TEXT_CHARS_PER_ROUND`]（200）字符 +1 轮，加成封顶 [`PLAIN_TEXT_MAX_BONUS`]
/// （16）轮，即纯文本预算至多 8 + 16 = 24 轮；不足 200 字符仍为基线 8 轮。
///
/// JSON 但非对象、字段缺失或类型不对仍回退基线——预算是上限不是承诺，
/// 拿不准时宁可少给。
pub(super) fn round_budget(description: Option<&str>) -> usize {
    let Some(text) = description.map(str::trim).filter(|t| !t.is_empty()) else {
        return MAX_ROUNDS;
    };
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        // 非 JSON 的纯文本：按字符数给额度，每 200 字符 +1 轮，加成封顶 16 轮。
        let bonus = (text.chars().count() / PLAIN_TEXT_CHARS_PER_ROUND).min(PLAIN_TEXT_MAX_BONUS);
        return (MAX_ROUNDS + bonus).min(MAX_ROUNDS_CAP);
    };
    let Value::Object(card) = value else {
        // JSON 但非对象：按现有逻辑回退基线。
        return MAX_ROUNDS;
    };
    let count = |key: &str| card.get(key).and_then(Value::as_array).map_or(0, Vec::len);
    (MAX_ROUNDS + count("files_allow") + count("selfcheck")).min(MAX_ROUNDS_CAP)
}

/// 交付完整性的前置分类：正文或文件有一非空即有交付（None）；皆空才按停轮
/// 原因拆成可诊断的三类（Some(原因)）。别让笼统文案把诊断带偏——r6 实测
/// tool_limit 被误读成「模型故障」，多花了一轮排查。
pub(super) fn empty_delivery_reason(
    last_stop: &str,
    delivered_empty: bool,
    files_empty: bool,
) -> Option<&'static str> {
    if !delivered_empty || !files_empty {
        return None;
    }
    // tool_limit 已放宽为「部分交付进核对」（2026-12-26 用户裁定）：不在适配层判死，
    // 由 mark_tool_limit_partial 标注后交语义核对按证据裁定。
    if last_stop == "tool_limit" {
        return None;
    }
    Some(match last_stop {
        "empty" => "模型返回空响应（无正文、无工具调用），续跑后仍为空",
        _ => "模型未产出任何正文或交付文件",
    })
}

/// tool_limit 部分交付标注：达到工具轮次上限不再判「无交付」，已有正文与落盘
/// 文件作为部分交付加标注后进入核对，由核对器按证据裁定完成度（2026-12-26 用户裁定）。
pub(super) fn mark_tool_limit_partial(delivered: &str, files_empty: bool) -> String {
    let note = if files_empty {
        "[worker 达到工具轮次上限（轮次预算耗尽），未产出交付文件，以下为部分交付，未完成部分以核对结论为准]"
    } else {
        "[worker 达到工具轮次上限（轮次预算耗尽），以下为部分交付（含已落盘文件），未完成部分以核对结论为准]"
    };
    if delivered.trim().is_empty() {
        note.to_string()
    } else {
        format!("{note}\n{delivered}")
    }
}
