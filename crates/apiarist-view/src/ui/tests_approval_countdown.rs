//! 会话流 approval 卡倒计时（#50①）的纯函数单测：文案口径与 tick 开关。

#[cfg(test)]
mod tests {

    use crate::ui::approval_countdown::{countdown_text, has_live_countdown};
    use crate::ui::types::MessageItem;
    use serde_json::{json, Value};

    /// 造一张会话流里的 approval 卡：`expiresAt` 传 `Value::Null` 表示老数据没有这个字段。
    fn card(status: &str, expires_at: Value) -> MessageItem {
        let mut payload = json!({
            "requestId": "r-1",
            "status": status,
            "summary": "写目录外文件",
            "scope": "/",
        });
        if !expires_at.is_null() {
            payload["expiresAt"] = expires_at;
        }
        let content = payload.to_string();
        MessageItem {
            key: "db-r-1".into(),
            role: "assistant".into(),
            kind: Some("approval".into()),
            raw_content: content.clone(),
            content,
            reasoning: None,
            reasoning_open: false,
            tool_open: false,
            created_at: String::new(),
            payload: Some(payload),
        }
    }

    /// 取倒计时文案：**统一走这里**，参数形状别自己拼（payload 取的是 `payload` 而非 `content`）。
    fn text(status: &str, expires_at: Value, now_ms: i64) -> String {
        let m = card(status, expires_at);
        countdown_text(m.payload.as_ref(), now_ms)
    }

    #[test]
    fn countdown_text_empty_without_expiry_field() {
        let now = 1_800_000_000_000_i64;
        assert_eq!(
            countdown_text(None, now),
            "",
            "payload 整个不存在时不显示倒计时"
        );
        assert_eq!(
            text("pending", Value::Null, now),
            "",
            "卡片没有 expiresAt 字段时不显示倒计时"
        );
    }

    #[test]
    fn countdown_text_rounds_leftover_up_to_whole_second() {
        let now = 1_800_000_000_000_i64;
        assert_eq!(
            text("pending", json!(now + 30_000), now),
            "还剩 30 秒",
            "剩余 30000 毫秒显示还剩 30 秒"
        );
        assert_eq!(
            text("pending", json!(now + 30_500), now),
            "还剩 31 秒",
            "剩余 30500 毫秒向上取整显示还剩 31 秒"
        );
        assert_eq!(
            text("pending", json!(now + 1_000), now),
            "还剩 1 秒",
            "剩余 1000 毫秒显示还剩 1 秒"
        );
        assert_eq!(
            text("pending", json!(now + 1), now),
            "还剩 1 秒",
            "剩余 1 毫秒向上取整显示还剩 1 秒"
        );
    }

    #[test]
    fn countdown_text_says_pending_settle_once_deadline_passes() {
        let now = 1_800_000_000_000_i64;
        assert_eq!(
            text("pending", json!(now), now),
            "即将按超时处理",
            "截止时刻等于当前时刻时显示即将按超时处理"
        );
        assert_eq!(
            text("pending", json!(now - 1), now),
            "即将按超时处理",
            "截止时刻刚过 1 毫秒时显示即将按超时处理"
        );
        assert_eq!(
            text("pending", json!(now - 300_000), now),
            "即将按超时处理",
            "截止时刻过去 300000 毫秒时显示即将按超时处理"
        );
    }

    #[test]
    fn countdown_text_ignores_non_positive_expiry() {
        let now = 1_800_000_000_000_i64;
        assert_eq!(
            text("pending", json!(0), now),
            "",
            "截止时刻为 0 时不显示倒计时"
        );
        assert_eq!(
            text("pending", json!(-5), now),
            "",
            "截止时刻为负数时不显示倒计时"
        );
        assert_eq!(
            text("pending", json!("1800000000000"), now),
            "",
            "截止时刻为字符串时不显示倒计时"
        );
        assert!(
            !has_live_countdown(&[card("pending", json!(0))], now),
            "截止时刻为 0 的卡不跑秒级 tick"
        );
    }

    #[test]
    fn live_countdown_needs_pending_card_with_future_expiry() {
        let now = 1_800_000_000_000_i64;
        assert!(!has_live_countdown(&[], now), "没有消息时不跑秒级 tick");
        assert!(
            has_live_countdown(&[card("pending", json!(now + 60_000))], now),
            "pending 且截止时刻在未来时跑秒级 tick"
        );
        assert!(
            !has_live_countdown(&[card("pending", json!(now))], now),
            "截止时刻等于当前时刻时不跑秒级 tick"
        );
        assert!(
            !has_live_countdown(&[card("pending", json!(now - 1))], now),
            "截止时刻在过去时不跑秒级 tick"
        );
        assert!(
            !has_live_countdown(&[card("once", json!(now + 60_000))], now),
            "已裁定的卡不跑秒级 tick"
        );
        assert!(
            !has_live_countdown(&[card("pending", Value::Null)], now),
            "老数据没有截止时刻时不跑秒级 tick"
        );
    }

    #[test]
    fn live_countdown_treats_missing_status_as_pending() {
        let now = 1_800_000_000_000_i64;
        assert!(
            has_live_countdown(&[card("", json!(now + 60_000))], now),
            "空档位按 pending 处理并跑秒级 tick"
        );

        let payload = json!({
            "requestId": "r-1",
            "summary": "x",
            "scope": "/",
            "expiresAt": now + 60_000
        });
        let content = payload.to_string();
        let m = MessageItem {
            key: "db-r-1-no-status".into(),
            role: "assistant".into(),
            kind: Some("approval".into()),
            raw_content: content.clone(),
            content,
            reasoning: None,
            reasoning_open: false,
            tool_open: false,
            created_at: String::new(),
            payload: Some(payload),
        };
        assert!(
            has_live_countdown(&[m], now),
            "payload 缺少 status 字段时按 pending 处理并跑秒级 tick"
        );
    }
}
