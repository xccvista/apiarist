//! 侧栏的取值口径：缺什么写什么，`0` 与「没有」绝不混为一谈。

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::time_ago;

use super::DASH;

/// 字符串字段；缺失或空串一律记「—」。
pub(super) fn text(row: &Value, key: &str) -> String {
    row.get(key)
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| DASH.to_string())
}

/// 整数字段原样成文：`0` 是合法值（引用数、字节数），不能当成缺失。
pub(super) fn number(row: &Value, key: &str) -> String {
    row.get(key)
        .and_then(|v| v.as_i64())
        .map(|n| n.to_string())
        .unwrap_or_else(|| DASH.to_string())
}

/// 布尔字段译成「是 / 否」；内核没给这个键时记「—」，不默认成「否」。
pub(super) fn boolean(row: &Value, key: &str) -> String {
    match row.get(key).and_then(|v| v.as_bool()) {
        Some(true) => "是".to_string(),
        Some(false) => "否".to_string(),
        None => DASH.to_string(),
    }
}

/// 内核的时间列是 epoch 秒；换成人能读的相对时间，缺失或解析不了记「—」。
pub(super) fn epoch_text(row: &Value, key: &str, now_utc: DateTime<Utc>) -> String {
    let Some(secs) = row.get(key).and_then(|v| v.as_i64()) else {
        return DASH.to_string();
    };
    if secs <= 0 {
        return DASH.to_string();
    }
    let ago = DateTime::from_timestamp(secs, 0)
        .map(|at| time_ago(now_utc, &at.to_rfc3339()))
        .unwrap_or_default();
    if ago.is_empty() {
        DASH.to_string()
    } else {
        ago
    }
}

/// 详情里的数组（`events` / `refs`）；详情没到或键缺失返回空列表。
pub(super) fn detail_list(detail: Option<&Value>, key: &str) -> Vec<Value> {
    detail
        .and_then(|d| d.get(key))
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
}
