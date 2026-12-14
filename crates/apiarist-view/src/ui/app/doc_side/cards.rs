//! 侧栏六张卡的内容：一张卡一个函数，标题与行的顺序在这里一次定死。

use chrono::{DateTime, Utc};
use serde_json::Value;

use crate::asset_format::{asset_state_label, fmt_size};

use super::fields::{boolean, detail_list, epoch_text, number, text};
use super::{DocCard, DASH, DETAIL_PENDING, DOC_SIDE_HASH_PREFIX, DOC_SIDE_MAX_ITEMS};

/// 标签卡：类型 / 状态 / 来源。状态用资产页同一套中文标签，两处口径不得分叉。
pub(super) fn tags_card(row: &Value) -> DocCard {
    let state = asset_state_label(row.get("state").and_then(|v| v.as_str()).unwrap_or(""));
    DocCard {
        title: "标签",
        rows: vec![
            ("类型".to_string(), text(row, "kind")),
            (
                "状态".to_string(),
                if state.is_empty() {
                    DASH.to_string()
                } else {
                    state
                },
            ),
            ("来源".to_string(), text(row, "origin")),
        ],
    }
}

/// 修改信息卡：大小 / 内容指纹 / 引用数 / 创建与最近修改时间。
pub(super) fn revision_card(row: &Value, now_utc: DateTime<Utc>) -> DocCard {
    let hash = text(row, "content_hash");
    let hash = if hash == DASH {
        hash
    } else {
        hash.chars().take(DOC_SIDE_HASH_PREFIX).collect()
    };
    let size = row
        .get("size")
        .and_then(|v| v.as_i64())
        .filter(|n| *n >= 0)
        .map(|n| fmt_size(n as u64))
        .unwrap_or_else(|| DASH.to_string());
    DocCard {
        title: "修改信息",
        rows: vec![
            ("大小".to_string(), size),
            ("内容指纹".to_string(), hash),
            ("引用数".to_string(), number(row, "ref_count")),
            ("创建于".to_string(), epoch_text(row, "created_at", now_utc)),
            (
                "最近修改".to_string(),
                epoch_text(row, "updated_at", now_utc),
            ),
        ],
    }
}

/// 来源会话卡：哪一会话产出的、原始路径在哪。
pub(super) fn source_card(row: &Value) -> DocCard {
    let session = row
        .get("session_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("手动登记")
        .to_string();
    DocCard {
        title: "来源会话",
        rows: vec![
            ("会话".to_string(), session),
            ("原始路径".to_string(), text(row, "path")),
        ],
    }
}

/// 变动分析卡：`detail.events` 的时间线（内核 append-only）。
pub(super) fn changes_card(detail: Option<&Value>, now_utc: DateTime<Utc>) -> DocCard {
    if detail.is_none() {
        return DocCard {
            title: "变动分析",
            rows: vec![("变动时间线".to_string(), DETAIL_PENDING.to_string())],
        };
    }
    let events = detail_list(detail, "events");
    if events.is_empty() {
        return DocCard {
            title: "变动分析",
            rows: vec![("变动时间线".to_string(), "无记录".to_string())],
        };
    }
    let rows = events
        .iter()
        .take(DOC_SIDE_MAX_ITEMS)
        .map(|e| {
            let at = epoch_text(e, "at", now_utc);
            (at, text(e, "action"))
        })
        .collect();
    DocCard {
        title: "变动分析",
        rows,
    }
}

/// 「什么时候可以删除」卡：内核给的可删除条件 + 是否可恢复。
pub(super) fn purge_card(row: &Value, detail: Option<&Value>) -> DocCard {
    let condition = match detail {
        None => DETAIL_PENDING.to_string(),
        Some(d) => match d.get("delete_condition").and_then(|v| v.as_str()) {
            Some(s) if !s.is_empty() => s.to_string(),
            _ => DASH.to_string(),
        },
    };
    DocCard {
        title: "什么时候可以删除",
        rows: vec![
            ("可删除条件".to_string(), condition),
            ("可恢复".to_string(), boolean(row, "restorable")),
        ],
    }
}

/// 引用信号卡：引用数（行上就有）+ 详情里可追溯的引用对象。
pub(super) fn refs_card(row: &Value, detail: Option<&Value>) -> DocCard {
    let mut rows = vec![("引用数".to_string(), number(row, "ref_count"))];
    if detail.is_none() {
        rows.push(("引用对象".to_string(), DETAIL_PENDING.to_string()));
        return DocCard {
            title: "引用信号",
            rows,
        };
    }
    let refs = detail_list(detail, "refs");
    if refs.is_empty() {
        rows.push(("引用对象".to_string(), "无引用".to_string()));
        return DocCard {
            title: "引用信号",
            rows,
        };
    }
    for rf in refs.iter().take(DOC_SIDE_MAX_ITEMS) {
        rows.push((text(rf, "kind"), text(rf, "ref_id")));
    }
    DocCard {
        title: "引用信号",
        rows,
    }
}
