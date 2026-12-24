//! dispatch 分支：draft（第 1/1 片）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_draft_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "draft/list" => match app.store.session_drafts_all() {
            Ok(drafts) => result_frame(id, json!({ "drafts": drafts })),
            Err(e) => error_frame(id, &e.to_string()),
        },

        "draft/set" => {
            let sid = param_str(params, "sessionId");
            let text = param_str(params, "text");
            match app.store.session_draft_set(sid, text) {
                Ok(_) => result_frame(id, json!({ "ok": true })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
