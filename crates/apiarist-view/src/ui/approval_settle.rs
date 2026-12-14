//! 会话流 approval 卡的就地结算（#48）。
//!
//! 用户点卡片上的「允许一次 / 本会话允许 / 拒绝」后，内核把库里那一行改成终态，
//! 但视图手上的消息是早先 `session/load` 进来的——不就地改写的话，卡片会一直停在
//! 「等待确认」摆着已经点过的按钮，看起来就像按钮没反应。
//!
//! 这里只改内存里 payload 的 `status` 一个字段，事实仍以内核那一行为准：
//! 下次 `session/load` 读回的就是同一个终态，不存在两套状态。

use serde_json::Value;

use super::types::MessageItem;

/// 决策 → 卡片档位。与内核 `permission::approval_card::card_status_of` 同一张表；
/// 渲染侧 `approval_card_body` 认的就是这几个值（其余一律显示「已拒绝」）。
pub(crate) fn approval_status_of_decision(decision: &str) -> &'static str {
    match decision {
        "allow_once" => "once",
        "allow_session" => "session",
        _ => "denied",
    }
}

/// 终态帧（`permission/resolved`）→ 卡片档位（#50①）。
///
/// 优先用内核给的 `status`：内核在三条收尾路径上都已经算出该落哪一档，视图不必重算一遍。
/// 帧里没有 `status` 时按 `reason` 兜底，但只兜没有歧义的两档——`reason=resolved` 的档位
/// 取决于用户当时点了哪个按钮，猜一个只会把「已允许」显示成「已拒绝」，不如不改。
pub(crate) fn resolved_card_status(params: &Value) -> Option<&str> {
    if let Some(s) = params.get("status").and_then(|v| v.as_str()) {
        if !s.is_empty() {
            return Some(s);
        }
    }
    match params.get("reason").and_then(|v| v.as_str()) {
        Some("timeout") => Some("timeout"),
        Some("cancelled") => Some("cancelled"),
        _ => None,
    }
}

/// 把会话流里 `request_id` 对应的 approval 卡就地改成 `status`，返回改写的条数。
///
/// 只认 `kind == "approval"` 且 payload 里 `requestId` 相等的行；payload 不是对象
/// （老数据、半截 JSON）时跳过——不凭空造一张卡出来。
pub(crate) fn settle_approval_card(
    messages: &mut [MessageItem],
    request_id: &str,
    status: &str,
) -> usize {
    if request_id.is_empty() {
        return 0;
    }
    let mut settled = 0;
    for m in messages.iter_mut() {
        if m.kind.as_deref() != Some("approval") {
            continue;
        }
        let Some(Value::Object(map)) = m.payload.as_mut() else {
            continue;
        };
        let rid = map
            .get("requestId")
            .and_then(|v| v.as_str())
            .unwrap_or_default();
        if rid != request_id {
            continue;
        }
        map.insert("status".into(), Value::String(status.to_string()));
        settled += 1;
    }
    settled
}
