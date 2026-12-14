//! dispatch 分支：sandbox（第 1/1 片）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_sandbox_1(
    _app: &Arc<App>,
    method: &str,
    _params: &Value,
    id: Value,
) -> String {
    match method {
        "sandbox/status" => result_frame(id, json!(crate::sandbox::preflight())),

        _ => UNHANDLED.to_string(),
    }
}
