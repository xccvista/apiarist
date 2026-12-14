//! dispatch 分支：write-intent（第 1/1 片）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_write_intent_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "write-intent/list" => {
            let path = params.get("path").and_then(|v| v.as_str());
            let state = params.get("state").and_then(|v| v.as_str());
            let limit = params.get("limit").and_then(|v| v.as_i64()).unwrap_or(100);
            match app.store.list_write_intents(path, state, limit) {
                Ok(rows) => result_frame(id, json!({ "intents": rows })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "write-intent/upgrade" => {
            let intent_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let session_id = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let lease_ms = params
                .get("leaseMs")
                .and_then(|v| v.as_i64())
                .unwrap_or(300_000);
            match app
                .store
                .upgrade_write_intent(intent_id, session_id, lease_ms)
            {
                Ok(true) => {
                    let row = app
                        .store
                        .list_write_intents(None, Some("pending"), 100)
                        .ok()
                        .and_then(|rows| rows.into_iter().find(|r| r.id == intent_id));
                    result_frame(id, json!({ "ok": true, "intent": row }))
                }
                Ok(false) => error_frame(id, "写意图不存在、已释放或不属于该会话"),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
