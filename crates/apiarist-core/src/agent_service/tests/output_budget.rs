//! 输出预算：事件按前缀装填、知识投影按整包体积计量、窗口断档判定。
//!
//! 回归点：早期实现「保留最新、丢掉最旧」事件并把 cursor 推到窗口末尾；知识投影
//! 只量句子数组，`returnedBytes` 也在回填前计量；布尔占位用 `true`（4 字节）探测、
//! 写回 `false`（5 字节）导致最终对象超 1 字节；删除 nodes/gaps 不置 `truncated`。

use super::super::inspect::size_of;
use super::super::inspect_events::fit_events_to_response;
use super::super::inspect_output::project_catalog;
use super::super::queries_events::window_verdict;
use serde_json::{json, Value};

fn catalog_page(title: &str, sentence: &str) -> Value {
    json!({
        "page": {
            "state": "current",
            "catalog": {
                "nodes": {"public-node": {"title": title}},
                "sentences": {"s1": {"node": "public-node", "text": sentence}},
                "gaps": []
            }
        }
    })
}

#[test]
fn fit_events_drops_payloads_until_within_budget() {
    let events = vec![
        json!({"seq": 1, "message": "m1", "payload": {"blob": "a".repeat(300)}}),
        json!({"seq": 2, "message": "m2", "payload": {"blob": "b".repeat(300)}}),
    ];
    let build = |events: Vec<Value>, omitted: bool| json!({"events": events, "hasMore": false, "payloadsOmitted": omitted});
    let (kept, omitted) = fit_events_to_response(&events, 200, &build);
    assert!(omitted, "超限时应报告已裁剪 payload");
    assert_eq!(kept.len(), 2, "去掉 payload 后两条都应装得下");
    assert!(kept[0]["payload"].is_null());
    assert_eq!(kept[0]["payloadOmitted"], json!(true));
    assert!(kept[1]["payload"].is_null(), "两条都要裁剪 payload");
    assert!(
        size_of(&build(kept, omitted)) <= 200,
        "预算按最终响应对象（含真实布尔值）计量"
    );
}

#[test]
fn fit_events_keeps_earliest_prefix_and_never_skips_delivered_seq() {
    // 复现审计场景：50 条连续事件、预算 4096。旧实现保留最后 23 条并把 cursor 推到 50，
    // 调用方按 cursor 续拉会永久跳过 1–27。新实现必须从 1 开始装。
    let views: Vec<Value> = (1..=50)
        .map(|i| {
            json!({
                "seq": i,
                "type": "task.progress",
                "category": "task",
                "message": "x".repeat(64),
                "workflowId": "w1",
                "taskId": "t1",
                "at": i,
                "payload": Value::Null,
            })
        })
        .collect();
    let total = views.len();
    let build = |events: Vec<Value>, omitted: bool| {
        let cursor = events.last().and_then(|e| e["seq"].as_i64()).unwrap_or(0);
        json!({
            "projectId": "p1",
            "events": events,
            "cursor": cursor,
            "hasMore": total > events.len(),
            "payloadsOmitted": omitted,
            "resyncRequired": false,
        })
    };
    let (kept, omitted) = fit_events_to_response(&views, 4096, &build);
    assert!(!kept.is_empty());
    assert_eq!(kept[0]["seq"], json!(1), "必须从最早事件开始装，不能丢头部");
    let last = kept.last().and_then(|e| e["seq"].as_i64()).unwrap_or(0);
    assert_eq!(
        last as usize,
        kept.len(),
        "交付的是连续前缀，cursor 与条数一致"
    );
    assert!(size_of(&build(kept, omitted)) <= 4096, "整个响应不超预算");
}

#[test]
fn fit_events_degrades_single_oversized_event_to_minimal_form() {
    let views = vec![json!({
        "seq": 9, "type": "task.progress", "category": "task",
        "message": "y".repeat(5_000), "workflowId": "w1", "taskId": "t1", "at": 1,
        "payload": {"blob": "z".repeat(5_000)},
    })];
    let build = |events: Vec<Value>, omitted: bool| json!({"events": events, "cursor": 9, "payloadsOmitted": omitted});
    let (kept, omitted) = fit_events_to_response(&views, 1_000, &build);
    assert!(omitted);
    assert_eq!(kept.len(), 1, "单条超限也要给最小表示，保证游标能前进");
    assert_eq!(kept[0]["seq"], json!(9));
    assert_eq!(kept[0]["truncated"], json!(true));
    assert_eq!(kept[0]["payload"], Value::Null);
    assert!(size_of(&build(kept, omitted)) <= 1_000);
}

#[test]
fn fit_events_rechecks_boolean_boundary_on_single_event() {
    // 回归：探测时用 `payloadsOmitted=true`（4 字节），写回 false（5 字节）会多 1 字节。
    // 先用对象本身的独立计量锁定真正边界：3876 字符时 true=4096、false=4097。
    let raw = |message_len: usize, omitted: bool| -> usize {
        let event = json!({
            "seq": 1, "type": "task.progress", "category": "task",
            "message": "a".repeat(message_len),
            "workflowId": "w1", "taskId": "t1", "at": 1,
            "payload": Value::Null,
        });
        size_of(&json!({
            "projectId": "p1", "events": [event], "cursor": 1,
            "hasMore": false, "payloadsOmitted": omitted, "resyncRequired": false,
        }))
    };
    assert_eq!(raw(3_876, true), 4_096, "边界前提：true 恰好 4096");
    assert_eq!(
        raw(3_876, false),
        4_097,
        "边界前提：写法回 false 会超 1 字节"
    );
    assert_eq!(raw(3_875, false), 4_096);
    let fits = |message_len: usize, max: usize| -> bool {
        let views = vec![json!({
            "seq": 1, "type": "task.progress", "category": "task",
            "message": "a".repeat(message_len),
            "workflowId": "w1", "taskId": "t1", "at": 1,
            "payload": Value::Null,
        })];
        let build = |events: Vec<Value>, omitted: bool| {
            let cursor = events.last().and_then(|e| e["seq"].as_i64()).unwrap_or(0);
            json!({
                "projectId": "p1", "events": events, "cursor": cursor,
                "hasMore": false, "payloadsOmitted": omitted, "resyncRequired": false,
            })
        };
        let (kept, omitted) = fit_events_to_response(&views, max, &build);
        let out = build(kept, omitted);
        size_of(&out) <= max
    };
    // 3875 恰好装下，3876/3877 必须被裁剪到不超限。
    for len in [3_875usize, 3_876, 3_877, 3_880, 4_096] {
        assert!(fits(len, 4_096), "消息 {len} 字符时最终响应不得超 4096");
    }
}

#[test]
fn window_verdict_reports_gap_only_when_kernel_actually_truncated() {
    // 探测请求 5001：历史恰好 5000 条时内核只返回 5000（少于请求），完整历史不误报。
    assert_eq!(window_verdict(5_001, 5_000, Some(1), 0), (true, false));
    assert_eq!(window_verdict(5_001, 5_000, Some(101), 100), (true, false));
    // 5001 条全部返满且首条晚于 after+1：窗口外还有游标之后的事件。
    assert_eq!(window_verdict(5_001, 5_001, Some(2), 0), (true, true));
    // 返满 5001 但首条就是 after+1（或无更早事件）：游标之后没有漏读。
    assert_eq!(window_verdict(5_001, 5_001, Some(1), 0), (true, false));
    assert_eq!(window_verdict(5_001, 4_500, Some(1), 0), (true, false));
    // 普通窗口被填满且首条晚于游标：必须继续扩大窗口，不能提前判定断档。
    assert_eq!(
        window_verdict(1_000, 1_000, Some(5), 0),
        (false, false),
        "未到探测上限时窗口被填满必须继续扩大窗口"
    );
    assert_eq!(window_verdict(1_000, 999, Some(5), 0), (true, false));
}

#[test]
fn project_catalog_returned_bytes_matches_real_payload_size() {
    let w = catalog_page("公开节点", &"句".repeat(80));
    let out = project_catalog(&w, "p1", "spec1", &["public-node".to_string()], 256);
    let actual = out.to_string().len();
    assert!(
        actual <= 256,
        "整个响应必须落在 maxBytes 内: {actual} / {out}"
    );
    assert_eq!(out["truncated"], json!(true));
    assert_eq!(
        out["returnedBytes"].as_u64().map(|v| v as usize),
        Some(actual),
        "returnedBytes 必须是含自身在内的真实体积"
    );
}

#[test]
fn project_catalog_rechecks_boolean_boundary_when_everything_fits() {
    // 找一个标题长度，使「全部装下、truncated=false、returnedBytes=256」时恰好 256 字节。
    // 旧实现探测用 truncated=true（4 字节）会放过它，写回 false（5 字节）后变成 257。
    let probe = |len: usize, returned: usize, truncated: bool| -> usize {
        size_of(&json!({
            "projectId": "p1",
            "specId": "spec1",
            "state": "current",
            "nodes": [{"id": "public-node", "title": "x".repeat(len)}],
            "sentences": [],
            "gaps": [],
            "truncated": truncated,
            "returnedBytes": returned,
            "maxBytes": 256,
        }))
    };
    // 旧实现用 truncated=true（4 字节）探测：84 字符时 true=256 恰好放行，
    // 写回 false 变 257 越界 1 字节。83 字符才是 false=256 的合法边界。
    let len = (1..=200)
        .find(|len| probe(*len, 256, true) == 256 && probe(*len, 256, false) == 257)
        .expect("应存在旧探测恰好放行、真实写法越界的标题长度");
    assert_eq!(len, 84, "真实边界是 84 字符");
    assert_eq!(probe(83, 256, false), 256);
    let w = json!({
        "page": {
            "state": "current",
            "catalog": {
                "nodes": {"public-node": {"title": "x".repeat(len)}},
                "sentences": {},
                "gaps": []
            }
        }
    });
    let out = project_catalog(&w, "p1", "spec1", &["public-node".to_string()], 256);
    let actual = out.to_string().len();
    assert!(actual <= 256, "边界对象不得超 1 字节: {actual} / {out}");
    assert_eq!(
        out["returnedBytes"].as_u64().map(|v| v as usize),
        Some(actual)
    );
}

#[test]
fn project_catalog_shrinks_oversized_node_titles_instead_of_overflowing() {
    let w = catalog_page(&"标".repeat(150), "结论");
    let out = project_catalog(&w, "p1", "spec1", &["public-node".to_string()], 256);
    let actual = out.to_string().len();
    assert!(actual <= 256, "标题超限时要继续删骨架: {actual} / {out}");
    assert_eq!(
        out["nodes"],
        json!([]),
        "装不下的节点骨架先删，句子仍可在剩余预算内保留"
    );
    assert_eq!(out["truncated"], json!(true), "删了节点必须标记截断");
}

#[test]
fn project_catalog_marks_truncated_when_only_gaps_are_dropped() {
    let w = json!({
        "page": {
            "state": "current",
            "catalog": {
                "nodes": {"public-node": {"title": "节点"}},
                "sentences": {},
                "gaps": ["gap-0001", "gap-0002", "gap-0003", "gap-0004"]
            }
        }
    });
    let allowed: Vec<String> = [
        "public-node",
        "gap-0001",
        "gap-0002",
        "gap-0003",
        "gap-0004",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let full = project_catalog(&w, "p1", "spec1", &allowed, 4_096);
    assert_eq!(full["gaps"], json!(allowed[1..]));
    assert_eq!(full["truncated"], json!(false), "全部装下不应标记截断");
    let budget = size_of(&full) - 5;
    let out = project_catalog(&w, "p1", "spec1", &allowed, budget);
    assert!(
        out["gaps"].as_array().map(Vec::len).unwrap_or(9) < 4,
        "预算收紧后应删掉部分 gaps: {out}"
    );
    assert_eq!(out["truncated"], json!(true), "删了 gaps 必须标记截断");
    assert!(out.to_string().len() <= budget);
}
