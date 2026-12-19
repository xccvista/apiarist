//! 事件输出投影与预算装填（从 `inspect_output` 拆出以控制文件长度）。

use super::inspect_output::{size_of, strip_internal_session_fields};
use serde_json::{json, Value};

#[cfg(test)]
pub(super) fn event_view(e: &Value) -> Value {
    event_view_owned(e.clone())
}

/// 消费已拥有的事件对象，避免先克隆整条再复制 payload。
pub(super) fn event_view_owned(mut event: Value) -> Value {
    let payload = match event.get_mut("payload") {
        Some(payload) => {
            strip_internal_session_fields(payload);
            std::mem::take(payload)
        }
        None => Value::Null,
    };
    json!({
        "seq": event["seq"].as_i64().unwrap_or(0),
        "type": event["type"].as_str().unwrap_or(""),
        "category": event["category"].as_str().unwrap_or(""),
        "message": event["message"].as_str().unwrap_or(""),
        "workflowId": event["scope_id"],
        "taskId": event["task_id"],
        "at": event["at"].as_i64().unwrap_or(0),
        "payload": payload,
    })
}

/// 事件装填：从最早的事件开始装，返回**前缀**而不是「保留最新、丢最旧」。
///
/// `build(events, payloads_omitted)` 负责把候选事件按真实布尔值组装成最终响应对象；
/// 预算按这个对象的实际体积判定。单条事件仍超限时退化为最小表示（消息逐级截断、
/// payload 置空），并**再次复验**最终对象体积。返回值保证
/// `size_of(build(events, omitted)) <= max_bytes`（除非 max_bytes 连最小骨架都放不下）。
pub(super) fn fit_events_to_response(
    views: &[Value],
    max_bytes: usize,
    build: &dyn Fn(Vec<Value>, bool) -> Value,
) -> (Vec<Value>, bool) {
    let max_bytes = max_bytes.max(1);
    let total = views.len();
    if total == 0 {
        return (Vec::new(), false);
    }
    // 先试全量完整 payload，再试全量去 payload（与原语义一致：条数优先于保留 payload）。
    let all: Vec<Value> = views.to_vec();
    if size_of(&build(all.clone(), false)) <= max_bytes {
        return (all, false);
    }
    let all_stripped: Vec<Value> = all.iter().map(strip_payload).collect();
    if size_of(&build(all_stripped.clone(), true)) <= max_bytes {
        return (all_stripped, true);
    }
    if total == 1 {
        return (
            vec![minimal_event_response(&views[0], max_bytes, build)],
            true,
        );
    }
    // 去掉 payload 后体积随前缀条数单调不减：二分找最大可装下的 k < total。
    let fits_stripped = |k: usize| {
        let prefix: Vec<Value> = views[..k].iter().map(strip_payload).collect();
        size_of(&build(prefix, true)) <= max_bytes
    };
    if !fits_stripped(1) {
        return (
            vec![minimal_event_response(&views[0], max_bytes, build)],
            true,
        );
    }
    let (mut lo, mut hi) = (1usize, total - 1);
    while lo < hi {
        let mid = lo + (hi - lo).div_ceil(2);
        if fits_stripped(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let k = lo;
    let full_prefix: Vec<Value> = views[..k].to_vec();
    if size_of(&build(full_prefix.clone(), false)) <= max_bytes {
        return (full_prefix, false);
    }
    let stripped: Vec<Value> = views[..k].iter().map(strip_payload).collect();
    (stripped, true)
}

fn minimal_event_response(
    view: &Value,
    max_bytes: usize,
    build: &dyn Fn(Vec<Value>, bool) -> Value,
) -> Value {
    let check = |event: Value| size_of(&build(vec![event], true)) <= max_bytes;
    minimal_event_within(view, &check)
}

/// 去掉单条事件的 payload，并标记已省略。
fn strip_payload(event: &Value) -> Value {
    let mut out = event.clone();
    if out["payload"].is_null() {
        return out;
    }
    out["payload"] = Value::Null;
    out["payloadOmitted"] = json!(true);
    out
}

/// 单条事件仍超预算时的最小表示：保留定位字段，逐级截断消息直到最终对象装得下。
fn minimal_event_within(event: &Value, fits: &dyn Fn(Value) -> bool) -> Value {
    for cap in [200usize, 80, 32, 8, 0] {
        let candidate = minimal_event(event, cap);
        if fits(candidate.clone()) {
            return candidate;
        }
    }
    // 连定位字段都放不下：先退化为仅 seq + 标记；仍放不下时只留 seq 供游标前进。
    let seq = event["seq"].as_i64().unwrap_or(0);
    let core = json!({
        "seq": seq,
        "payload": Value::Null,
        "payloadOmitted": true,
        "truncated": true,
    });
    if fits(core.clone()) {
        return core;
    }
    json!({ "seq": seq })
}

fn minimal_event(event: &Value, message_chars: usize) -> Value {
    let message = event["message"].as_str().unwrap_or("");
    let message: String = message.chars().take(message_chars).collect();
    json!({
        "seq": event["seq"].as_i64().unwrap_or(0),
        "type": event["type"].as_str().unwrap_or(""),
        "category": event["category"].as_str().unwrap_or(""),
        "workflowId": event["workflowId"],
        "taskId": event["taskId"],
        "at": event["at"].as_i64().unwrap_or(0),
        "message": message,
        "payload": Value::Null,
        "payloadOmitted": true,
        "truncated": true,
    })
}
