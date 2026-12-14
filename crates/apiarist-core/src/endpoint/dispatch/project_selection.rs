//! dispatch 分支：project 选择（project/select）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_project_selection(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "project/select" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match app.store.settings_set("ui.activeProject", &json!(pid)) {
                Ok(_) => result_frame(id, json!({ "ok": true, "activeProjectId": pid })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
