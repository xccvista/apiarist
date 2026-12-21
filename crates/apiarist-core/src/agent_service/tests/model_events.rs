//! 模型目录事件投影与游标计算（ADR 0040 D3）。

use serde_json::{json, Value};

use super::super::events_model::{build_model_batch, model_event_view};

fn notice(revision: i64, kind: &str, endpoint: &str, model: &str) -> Value {
    json!({
        "revision": revision,
        "kind": kind,
        "endpoint_id": endpoint,
        "model": model,
    })
}

#[test]
fn retired_event_projects_only_whitelisted_fields() {
    let raw = json!({
        "revision": 9,
        "kind": "model_retired",
        "endpoint_id": "ep-local",
        "model": "old-model",
        "replaced_by": ["new-a", "new-b"],
        "context_window": 999999,
        "profile": {"tags": ["legacy-tag"], "strengths": ["legacy-strength"]},
        "meta": {"vision": true, "state": "resident"}
    });

    let event = model_event_view(&raw).expect("退役事件应可投影");

    assert_eq!(
        event,
        json!({
            "revision": 9,
            "type": "model.retired",
            "endpointId": "ep-local",
            "model": "old-model",
            "replacedBy": ["new-a", "new-b"]
        })
    );
    let text = event.to_string();
    for leaked in [
        "999999",
        "legacy-tag",
        "legacy-strength",
        "context_window",
        "profile",
    ] {
        assert!(!text.contains(leaked), "退役事件不应携带 {leaked}: {text}");
    }
}

#[test]
fn event_projection_maps_known_kinds_and_drops_unknown_or_incomplete() {
    let changed = model_event_view(&notice(3, "model_changed", "ep", "m1")).expect("changed");
    assert_eq!(changed["type"], json!("model.changed"));
    assert!(
        changed.get("replacedBy").is_none(),
        "空替代列表应省略: {changed}"
    );
    let added = model_event_view(&notice(4, "model_added", "ep", "m2")).expect("added");
    assert_eq!(added["type"], json!("model.added"));
    assert!(model_event_view(&notice(5, "model_unknown", "ep", "m")).is_none());
    assert!(model_event_view(&json!({"revision": 6, "kind": "model_added"})).is_none());
}

#[test]
fn batch_filters_visible_endpoints_and_advances_cursor_over_hidden_notices() {
    let snapshot = json!({
        "catalogRevision": 10,
        "notices": [
            notice(9, "model_retired", "ep-hidden", "secret-old"),
            notice(10, "model_added", "ep-visible", "visible-new")
        ]
    });
    let visible = vec!["ep-visible".to_string()];

    let batch = build_model_batch(&snapshot, 8, 50, &visible);

    assert_eq!(batch.events.len(), 1, "隐藏端点事件不得交付");
    assert_eq!(batch.events[0]["model"], json!("visible-new"));
    assert_eq!(
        batch.page_cursor, 10,
        "无截断时游标应越过整页（含隐藏端点）"
    );
    assert_eq!(batch.visible_matched, 1);
    assert!(!batch.has_more_global);
}

#[test]
fn batch_with_only_hidden_notices_returns_empty_events_with_advanced_cursor() {
    let snapshot = json!({
        "catalogRevision": 9,
        "notices": [notice(9, "model_retired", "ep-hidden", "secret-old")]
    });
    let batch = build_model_batch(&snapshot, 8, 50, &["ep-visible".to_string()]);
    assert!(batch.events.is_empty());
    assert_eq!(batch.page_cursor, 9, "隐藏通知也要推进游标，避免反复拉取");
    assert_eq!(batch.delivered_cursor_and_more(8, 0), (9, false));
}

#[test]
fn batch_limit_truncation_advances_cursor_only_to_delivered_prefix() {
    let snapshot = json!({
        "catalogRevision": 12,
        "notices": [
            notice(10, "model_added", "ep", "m1"),
            notice(11, "model_added", "ep", "m2"),
            notice(12, "model_added", "ep", "m3")
        ]
    });
    let batch = build_model_batch(&snapshot, 9, 2, &[]);
    assert_eq!(batch.events.len(), 2);
    assert_eq!(batch.visible_matched, 3);
    assert_eq!(batch.page_cursor, 11, "被 limit 截断时不能跳过第 3 条");
    assert_eq!(batch.delivered_cursor_and_more(9, 2), (11, true));
    assert_eq!(batch.delivered_cursor_and_more(9, 1), (10, true));
}

#[test]
fn batch_reports_more_when_fetched_page_stops_before_catalog_revision() {
    let notices: Vec<Value> = (1..=100)
        .map(|rev| notice(rev, "model_added", "ep", &format!("m{rev}")))
        .collect();
    let snapshot = json!({ "catalogRevision": 150, "notices": notices });
    let batch = build_model_batch(&snapshot, 0, 100, &[]);
    assert_eq!(batch.events.len(), 100);
    assert_eq!(batch.page_cursor, 100);
    assert!(batch.has_more_global);
    assert_eq!(batch.delivered_cursor_and_more(0, 100), (100, true));
}
