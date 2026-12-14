//! dispatch 分支：changeset（第 1/1 片）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_changeset_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "changeset/list" => {
            let sid = params
                .get("sessionId")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            let dir = params
                .get("dir")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            let limit = params.get("limit").and_then(|v| v.as_i64()).unwrap_or(100);
            let before = params.get("before").and_then(|v| v.as_i64());
            match app.store.list_change_sets(sid, dir, limit, before) {
                Ok(changes) => {
                    let next_cursor = changes.last().map(|c| c.created_at);
                    result_frame(id, json!({ "changes": changes, "nextCursor": next_cursor }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "changeset/get" => {
            let change_id = params
                .get("changeId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match app.store.get_change_set(change_id) {
                Ok(Some(c)) => {
                    let diff = crate::diff::unified(
                        c.before_text.as_deref(),
                        c.after_text.as_deref(),
                        &c.path,
                    );
                    let mut obj = match serde_json::to_value(&c) {
                        Ok(v) => v,
                        Err(e) => return error_frame(id, &e.to_string()),
                    };
                    if let Some(map) = obj.as_object_mut() {
                        map.insert("diff".to_string(), json!(diff));
                    }
                    result_frame(id, json!({ "change": obj }))
                }
                Ok(None) => error_frame(id, "变更不存在"),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "changeset/summary" => {
            let sid = params
                .get("sessionId")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            match app.store.change_set_summary(sid) {
                Ok(dirs) => result_frame(id, json!({ "dirs": dirs, "total": dirs.len() })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "changeset/review" => {
            let sid = params
                .get("sessionId")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            let dir = params.get("dir").and_then(|v| v.as_str()).unwrap_or("");
            let decision = params
                .get("decision")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match app.store.set_change_review(sid, dir, decision) {
                Ok(_) => result_frame(id, json!({ "ok": true, "state": decision })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
