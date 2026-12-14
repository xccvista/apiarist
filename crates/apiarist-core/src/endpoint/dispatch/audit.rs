//! dispatch 分支：audit（第 1/1 片）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_audit_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "audit/list" => {
            let filter = crate::state::AuditFilter {
                session_id: params.get("sessionId").and_then(|v| v.as_str()),
                action: params.get("action").and_then(|v| v.as_str()),
                query: params.get("query").and_then(|v| v.as_str()),
                limit: params.get("limit").and_then(|v| v.as_i64()).unwrap_or(200),
                offset: params.get("offset").and_then(|v| v.as_i64()).unwrap_or(0),
            };
            let project_id = params.get("projectId").and_then(|v| v.as_str());
            match (
                app.store.list_audit_events_scoped(&filter, project_id),
                app.store.count_audit_events_scoped(&filter, project_id),
            ) {
                (Ok(events), Ok(total)) => {
                    result_frame(id, json!({ "events": events, "total": total }))
                }
                (Err(e), _) | (_, Err(e)) => error_frame(id, &e.to_string()),
            }
        }

        "audit/export" => {
            let filter = crate::state::AuditFilter {
                session_id: params.get("sessionId").and_then(|v| v.as_str()),
                action: params.get("action").and_then(|v| v.as_str()),
                query: params.get("query").and_then(|v| v.as_str()),
                limit: 100_000,
                offset: 0,
            };
            let project_id = params.get("projectId").and_then(|v| v.as_str());
            match (
                app.store.list_audit_events_scoped(&filter, project_id),
                app.store.count_audit_events_scoped(&filter, project_id),
            ) {
                (Ok(rows), Ok(total)) => {
                    let events = crate::audit::chain_events(&rows);
                    let head = events
                        .last()
                        .and_then(|e| e.get("chain_hash"))
                        .and_then(|v| v.as_str())
                        .unwrap_or(crate::audit::CHAIN_GENESIS)
                        .to_string();
                    result_frame(
                        id,
                        json!({
                            "events": events,
                            "total": total,
                            "chain": {
                                "algorithm": "sha256",
                                "genesis": crate::audit::CHAIN_GENESIS,
                                "head": head,
                                "event_count": rows.len(),
                            },
                        }),
                    )
                }
                (Err(e), _) | (_, Err(e)) => error_frame(id, &e.to_string()),
            }
        }

        "audit/verify" => {
            let events = match params.get("events").and_then(|v| v.as_array()) {
                Some(v) => v.clone(),
                None => return error_frame(id, "缺少 events 数组（audit/export 的导出内容）"),
            };
            let report = crate::audit::verify_chain(&events);
            let alert = params
                .get("alert")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut inbox_id: Option<String> = None;
            let mut alert_error: Option<String> = None;
            if alert && !report.ok {
                let pid =
                    match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                        Ok(p) => p,
                        Err(e) => return error_frame(id, &e.to_string()),
                    };
                match crate::audit::alert_broken_chain(&app.store, &pid, &report) {
                    Ok(item_id) => inbox_id = Some(item_id),
                    Err(e) => alert_error = Some(e.to_string()),
                }
            }
            result_frame(
                id,
                json!({
                    "ok": report.ok,
                    "checked": report.checked,
                    "brokenAt": report.broken_at,
                    "reason": report.reason,
                    "head": report.head,
                    "alerted": inbox_id.is_some(),
                    "inboxId": inbox_id,
                    "alertError": alert_error,
                }),
            )
        }

        _ => UNHANDLED.to_string(),
    }
}
