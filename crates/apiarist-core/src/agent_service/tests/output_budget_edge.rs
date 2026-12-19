//! 输出预算的最终降级分支：最小事件与 clamp_result。

use super::super::inspect::{clamp_result, size_of};
use super::super::inspect_events::fit_events_to_response;
use serde_json::{json, Value};

#[test]
fn fit_events_final_minimal_check_shrinks_message_or_fields_under_tiny_budget() {
    let views = vec![json!({
        "seq": 9, "type": "task.progress", "category": "task",
        "message": "m".repeat(5_000), "workflowId": "w1", "taskId": "t1", "at": 1,
        "payload": {"blob": "z".repeat(5_000)},
    })];
    let build = |events: Vec<Value>, omitted: bool| json!({"events": events, "cursor": 9, "payloadsOmitted": omitted});
    let (kept, omitted) = fit_events_to_response(&views, 200, &build);
    let out = build(kept.clone(), omitted);
    assert!(
        size_of(&out) <= 200,
        "最小事件也要复验最终体积: {} / {out}",
        size_of(&out)
    );
    assert_eq!(kept[0]["seq"], json!(9), "游标仍能前进");
}

#[test]
fn clamp_result_keeps_final_object_within_budget_after_extras() {
    let view = json!({
        "taskId": "t1", "workflowId": "w1", "status": "running", "terminal": false,
        "verified": false, "title": "任务".repeat(50),
        "evidence": "e".repeat(500), "claim": {"summary": "c".repeat(500)},
        "artifacts": ["a".repeat(200)],
        "workflowStatus": "running", "workflowTerminal": false,
    });
    let out = clamp_result(view, 260);
    assert!(
        size_of(&out) <= 260,
        "附加字段后仍必须落在预算内: {} / {out}",
        size_of(&out)
    );
    assert_eq!(out["truncated"], json!(true));
    assert_eq!(out["taskId"], json!("t1"));
    assert_eq!(out["workflowStatus"], json!("running"));
}

#[test]
fn size_of_matches_serialized_length_without_allocating_string() {
    let value = json!({
        "text": "中文\"转义\"\\换行\n",
        "nested": {"ok": true, "none": null, "nums": [1, 2, 3]}
    });
    assert_eq!(
        size_of(&value),
        serde_json::to_string(&value).expect("序列化").len()
    );
}
