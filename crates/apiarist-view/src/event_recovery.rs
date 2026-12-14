//! 断线重连后的增量事件恢复（P2-6）。
//!
//! 视图只在本地保存一个事件游标；批准类事件即使出现在响应里也一律忽略，
//! 避免重连后把用户裁定当成新请求再执行一次。本模块只做纯函数，
//! 不碰 GPUI / 网络，便于直接测试。

use serde_json::Value;
use std::collections::BTreeSet;

/// `client_cursors` 里给原生视图使用的稳定客户端标识。
pub const CLIENT_ID: &str = "apiarist-view";

/// 一次恢复最多接受多少种刷新区域，防止异常事件把界面刷爆。
const MAX_AREAS: usize = 16;

/// 一次批量恢复的结果。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RecoveryOutcome {
    /// 拉取后应写入 `view-state.json` 的游标。
    pub cursor: i64,
    /// 需要刷新的快照区域（已去重、排序）。
    pub areas: Vec<String>,
    /// 被过滤掉的字段 / 事件数（批准事件、坏事件、重复事件）。
    pub skipped: usize,
    /// 本地游标大于内核水位，说明数据目录被重置，需要回退全量快照。
    pub reset_required: bool,
}

/// 批准链路事件不参与重放：只入库审计，不在重连后重新触发副作用。
pub fn is_approval_kind(kind: &str) -> bool {
    matches!(
        kind,
        "permission.requested"
            | "permission.approved"
            | "permission.denied"
            | "permission.replied"
            | "permission.cancelled"
    )
}

/// 把一条可重放事件映射到视图快照区域；无法识别时返回 None。
pub fn area_for_event(event: &Value) -> Option<String> {
    let kind = event.get("kind")?.as_str()?.trim();
    if kind.is_empty() || is_approval_kind(kind) {
        return None;
    }
    match kind {
        "domain.changed" => event
            .get("payload")
            .and_then(|p| p.get("area"))
            .and_then(|a| a.as_str())
            .and_then(sanitize_area),
        "permission.granted" | "permission.revoked" => Some("permissions".to_string()),
        k if matches_kind(k, "session") => Some("sessions".to_string()),
        k if matches_kind(k, "project") => Some("projects".to_string()),
        k if matches_kind(k, "asset") => Some("assets".to_string()),
        k if matches_kind(k, "knowledge") => Some("knowledge".to_string()),
        k if matches_kind(k, "inbox") => Some("inbox".to_string()),
        k if matches_kind(k, "audit") => Some("audit".to_string()),
        k if matches_kind(k, "capability") => Some("capabilities".to_string()),
        k if matches_kind(k, "industry") => Some("industry".to_string()),
        k if matches_kind(k, "orchestration") => Some("orchestration".to_string()),
        k if matches_kind(k, "settings") => Some("settings".to_string()),
        _ => None,
    }
}

/// 同时接受 `area.kind` 与 `area/kind` 两种事件命名。
fn matches_kind(kind: &str, area: &str) -> bool {
    kind.strip_prefix(area)
        .is_some_and(|rest| rest.starts_with('.') || rest.starts_with('/'))
}

/// 区域名只接受短小的 ASCII 标识，避免事件载荷把界面状态污染成任意字符串。
fn sanitize_area(raw: &str) -> Option<String> {
    let area = raw.trim();
    if area.is_empty() || area.len() > 32 {
        return None;
    }
    if !area
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    Some(area.to_string())
}

/// 应用一页事件，得到需要刷新的区域和新游标。
///
/// `response_cursor` 是内核 `events/since` 返回的游标，`max_seq` 是内核水位。
/// 本地游标高于水位时判定为数据目录重置，要求视图回退全量快照。
pub fn apply_batch(
    events: &[Value],
    response_cursor: i64,
    previous: i64,
    max_seq: Option<i64>,
) -> RecoveryOutcome {
    if max_seq.is_some_and(|max| previous > max) || response_cursor < previous {
        return RecoveryOutcome {
            cursor: 0,
            areas: Vec::new(),
            skipped: events.len(),
            reset_required: true,
        };
    }
    let mut areas: BTreeSet<String> = BTreeSet::new();
    let mut skipped = 0usize;
    let mut last_seq = previous;
    for event in events {
        let Some(seq) = event.get("seq").and_then(|s| s.as_i64()) else {
            skipped = skipped.saturating_add(1);
            continue;
        };
        if seq <= previous {
            skipped = skipped.saturating_add(1);
            continue;
        }
        last_seq = last_seq.max(seq);
        match area_for_event(event) {
            Some(area) => {
                if areas.len() >= MAX_AREAS || !areas.insert(area) {
                    skipped = skipped.saturating_add(1);
                }
            }
            None => skipped = skipped.saturating_add(1),
        }
    }
    RecoveryOutcome {
        cursor: last_seq.max(response_cursor).max(previous),
        areas: areas.into_iter().collect(),
        skipped,
        reset_required: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn event(seq: i64, kind: &str, area: &str) -> Value {
        json!({
            "seq": seq,
            "kind": kind,
            "payload": { "area": area },
        })
    }

    #[test]
    fn approval_events_are_never_replayed() {
        assert!(is_approval_kind("permission.requested"));
        assert!(is_approval_kind("permission.approved"));
        assert!(is_approval_kind("permission.denied"));
        let ev = event(3, "permission.approved", "permissions");
        let out = apply_batch(&[ev], 3, 0, Some(3));
        assert!(out.areas.is_empty(), "批准事件不得触发布局刷新");
        assert_eq!(out.skipped, 1);
        assert_eq!(out.cursor, 3, "游标仍要推进，避免下次重复拉取");
    }

    #[test]
    fn domain_events_dedupe_areas_and_advance_cursor() {
        let events = vec![
            event(1, "domain.changed", "sessions"),
            event(2, "domain.changed", "sessions"),
            event(3, "permission.revoked", ""),
        ];
        let out = apply_batch(&events, 3, 0, Some(5));
        assert!(!out.reset_required);
        assert_eq!(
            out.areas,
            vec!["permissions".to_string(), "sessions".to_string()]
        );
        assert_eq!(out.cursor, 3);
        assert_eq!(out.skipped, 1, "重复区域只计一次跳过");
    }

    #[test]
    fn stale_cursor_triggers_snapshot_reset() {
        let out = apply_batch(&[], 12, 12, Some(4));
        assert!(out.reset_required);
        assert_eq!(out.cursor, 0);
        assert_eq!(out.skipped, 0);

        let out = apply_batch(&[event(5, "domain.changed", "assets")], 5, 7, Some(9));
        assert!(out.reset_required);
        assert_eq!(out.cursor, 0);
    }

    #[test]
    fn malformed_events_are_skipped_without_stalling_cursor() {
        let events = vec![
            json!({"seq": "bad", "kind": "domain.changed", "payload": {"area": "assets"}}),
            json!({"seq": 0, "kind": "domain.changed", "payload": {"area": "assets"}}),
            event(6, "unknown.kind", ""),
            event(7, "domain.changed", "bad area!"),
            event(8, "domain.changed", "assets"),
        ];
        let out = apply_batch(&events, 8, 0, Some(8));
        assert_eq!(out.areas, vec!["assets".to_string()]);
        assert_eq!(out.cursor, 8);
        assert_eq!(out.skipped, 4);
    }

    #[test]
    fn area_for_event_tolerates_missing_and_wrong_types() {
        assert!(area_for_event(&json!({})).is_none());
        assert!(area_for_event(&json!({"kind": 42})).is_none());
        assert_eq!(
            area_for_event(&json!({"kind": "orchestration/event"})),
            Some("orchestration".to_string())
        );
    }
}
