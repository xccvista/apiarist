//! worker：工作态账本注入（D2 MVP）。
//!
//! 编排 scope 的活跃账本条目（修正 / 约束 / 未决问题 / 上下文缺口）在拼任务卡时
//! 注入一段有界文本：worker 是无人值守执行者，父会话里口头定下的约束它看不到，
//! 不落进任务卡就会被违反。读取失败按「没有这份参考」降级为空串，不阻断派发。

use crate::state::Store;

/// 注入正文的字符预算（≈500 tokens）：账本是增强上下文，不得挤占任务定义。
/// 超出部分截断并注明条数被裁剪。
const LEDGER_BUDGET: usize = 1_500;

/// 收集 scope 的活跃账本条目并渲染为提示词正文；无条目 / 读取失败返回空串。
pub(crate) fn collect_ledger(store: &Store, scope_id: &str) -> String {
    let rows = match store.list_active_ledger(scope_id) {
        Ok(rows) => rows,
        Err(e) => {
            // 账本是增强不是硬依赖：读失败降级为空串，原因进日志。
            log::warn!("工作态账本读取失败，本任务卡不注入：{e}");
            return String::new();
        }
    };
    if rows.is_empty() {
        return String::new();
    }
    let mut out = String::new();
    let mut dropped = 0usize;
    for r in &rows {
        let line = format!("- [{}] {}\n", r.kind, r.content);
        if out.chars().count() + line.chars().count() > LEDGER_BUDGET {
            dropped += 1;
            continue;
        }
        out.push_str(&line);
    }
    if dropped > 0 {
        out.push_str(&format!("（另有 {dropped} 条因预算裁剪未注入）"));
    }
    out
}

/// 把账本段追加进任务卡正文：空串零字节，非空才出现「工作态账本」段。
pub(crate) fn push_ledger_section(user: &mut String, ledger: &str) {
    let ledger = ledger.trim();
    if ledger.is_empty() {
        return;
    }
    user.push_str(&format!(
        "\n\n[工作态账本 · 活跃约束] 以下是编排侧登记的修正与约束，全部视同已定，\
不要re-litigate：\n{ledger}"
    ));
}
