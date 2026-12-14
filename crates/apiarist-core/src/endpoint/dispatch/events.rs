//! dispatch 分支：events（第 1/1 片）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_events_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "events/since" => {
            let after = params
                .get("after")
                .and_then(|v| v.as_i64())
                .unwrap_or(0)
                .max(0);
            let client_id = params
                .get("clientId")
                .and_then(|v| v.as_str())
                .unwrap_or("default");
            let limit = params
                .get("limit")
                .and_then(|v| v.as_i64())
                .unwrap_or(200)
                .clamp(1, 1000);
            match (
                app.store.client_events_after(after, limit),
                app.store.client_max_seq(),
            ) {
                (Ok(events), Ok(max_seq)) => {
                    // 拉满一页时游标停在最后一条已投递事件；否则跳到水位（批准类事件不可重放）。
                    let last = events
                        .last()
                        .and_then(|e| e.get("seq"))
                        .and_then(serde_json::Value::as_i64)
                        .unwrap_or(after);
                    let cursor = if events.len() as i64 >= limit {
                        last
                    } else {
                        max_seq
                    }
                    .max(after);
                    if let Err(e) = app.store.client_cursor_set(client_id, cursor) {
                        return error_frame(id, &e.to_string());
                    }
                    result_frame(
                        id,
                        json!({
                            "events": events,
                            "cursor": cursor,
                            "maxSeq": max_seq,
                            "clientId": client_id,
                        }),
                    )
                }
                (Err(e), _) | (_, Err(e)) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
