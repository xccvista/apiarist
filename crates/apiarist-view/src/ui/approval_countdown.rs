//! 会话流 approval 卡的倒计时文案（#50①）。
//!
//! 截止时刻是**内核事实**：`ask()` 按等待上限算出 `expiresAt`（epoch 毫秒）写进卡片
//! payload，视图只读不回算——这里不出现任何秒数，两端口径不会分叉。
//!
//! 到点由内核落终态（`timeout`）并广播 `permission/resolved`，视图**不自作主张**判超时：
//! 本文件只把「还剩多少」说成人话，并把「还有没有值得倒数的卡」告诉 tick。

use serde_json::Value;

use super::types::MessageItem;

/// 卡片 payload 里的截止时刻（epoch 毫秒）。缺字段即老数据——宁可不显示，
/// 也不拿本地时钟编一个内核没承诺过的截止点。
fn expires_at_ms(payload: Option<&Value>) -> Option<i64> {
    payload?
        .get("expiresAt")
        .and_then(|v| v.as_i64())
        .filter(|ms| *ms > 0)
}

/// 是否「等待确认」。payload 没有 `status` 时按 pending 处理，与渲染侧
/// `approval_card_body` 的缺省口径一致——两处判据必须同形。
fn is_pending(payload: Option<&Value>) -> bool {
    let status = payload
        .and_then(|p| p.get("status"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    status.is_empty() || status == "pending"
}

/// 「还剩 N 秒」文案。`now_ms` 由调用方注入，保证可单测（同 `helpers_view.rs` 的时间口径）。
///
/// 只对 pending 卡有意义，非 pending 的档位由渲染侧提前返回，不进这里。
/// 没有 `expiresAt` 时返回空串，调用方整行不画。
pub(crate) fn countdown_text(payload: Option<&Value>, now_ms: i64) -> String {
    let Some(ms) = expires_at_ms(payload) else {
        return String::new();
    };
    let left = ms - now_ms;
    if left <= 0 {
        // 内核的超时收尾与广播之间总有几毫秒到几秒的间隙，这段时间卡片确实还没落终态，
        // 但说「还剩 0 秒」会把还没发生的事说成既成事实。
        return "即将按超时处理".to_string();
    }
    // 向上取整：还剩 0.4s 显示「还剩 1 秒」，倒数不会凭空跳过最后一秒。
    format!("还剩 {} 秒", (left + 999) / 1000)
}

/// 会话里是否还有**正在倒数**的 pending 卡：秒级 tick 的唯一开关。
///
/// 一张都没有（或老数据没有 `expiresAt`）时不该留一条常驻定时器空转重绘。
pub(crate) fn has_live_countdown(messages: &[MessageItem], now_ms: i64) -> bool {
    messages.iter().any(|m| {
        m.kind.as_deref() == Some("approval")
            && is_pending(m.payload.as_ref())
            && expires_at_ms(m.payload.as_ref()).is_some_and(|ms| ms > now_ms)
    })
}
