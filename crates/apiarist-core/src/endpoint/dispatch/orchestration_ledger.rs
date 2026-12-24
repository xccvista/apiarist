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
            let scope_id = param_str(params, "scopeId");
            let kind = param_str(params, "kind");
            let content = param_str(params, "content");
            match app.store.append_ledger_entry(scope_id, kind, content) {
                Ok(row) => result_frame(id, json!({ "entry": row })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/ledger/list" => {
            let scope_id = param_str(params, "scopeId");
            match app.store.list_active_ledger(scope_id) {
                Ok(rows) => result_frame(id, json!({ "scopeId": scope_id, "items": rows })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/ledger/close" => {
            let entry_id = param_str(params, "id");
            let reason = param_str(params, "reason");
            match app.store.close_ledger_entry(entry_id, reason) {
                Ok(()) => result_frame(id, json!({ "closed": true })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/ledger/supersede" => {
            let entry_id = param_str(params, "id");
            let by = param_str(params, "supersededBy");
            let reason = param_str(params, "reason");
            match app.store.supersede_ledger_entry(entry_id, by, reason) {
                Ok(()) => result_frame(id, json!({ "superseded": true })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
