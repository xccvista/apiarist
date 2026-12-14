//! dispatch 分支：编排工作态账本（orchestration/ledger/append|list|close|supersede）。
//!
//! D2 MVP：账本是编排 scope 的活约束清单，读写直通 Store（词表与状态机守卫在
//! Store 层），dispatch 只做参数解包与帧封装，不加业务语义。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_orchestration_ledger(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "orchestration/ledger/append" => {
            let scope_id = params.get("scopeId").and_then(|v| v.as_str()).unwrap_or("");
            let kind = params.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            let content = params.get("content").and_then(|v| v.as_str()).unwrap_or("");
            match app.store.append_ledger_entry(scope_id, kind, content) {
                Ok(row) => result_frame(id, json!({ "entry": row })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/ledger/list" => {
            let scope_id = params.get("scopeId").and_then(|v| v.as_str()).unwrap_or("");
            match app.store.list_active_ledger(scope_id) {
                Ok(rows) => result_frame(id, json!({ "scopeId": scope_id, "items": rows })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/ledger/close" => {
            let entry_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let reason = params.get("reason").and_then(|v| v.as_str()).unwrap_or("");
            match app.store.close_ledger_entry(entry_id, reason) {
                Ok(()) => result_frame(id, json!({ "closed": true })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/ledger/supersede" => {
            let entry_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let by = params
                .get("supersededBy")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let reason = params.get("reason").and_then(|v| v.as_str()).unwrap_or("");
            match app.store.supersede_ledger_entry(entry_id, by, reason) {
                Ok(()) => result_frame(id, json!({ "superseded": true })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
