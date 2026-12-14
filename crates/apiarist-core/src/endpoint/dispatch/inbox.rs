//! dispatch 分支：inbox（第 1/1 片）。

use crate::state::InboxItemInput;
use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

/// allPending 批量裁定一次最多纳入的待决条目数。
pub(super) const ALL_PENDING_LIMIT: i64 = 10_000;

pub(super) async fn dispatch_inbox_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "inbox/list" => {
            let all_projects = params
                .get("allProjects")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let pid = if all_projects {
                None
            } else {
                match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                    Ok(p) => Some(p),
                    Err(e) => return error_frame(id, &e.to_string()),
                }
            };
            let state = params.get("state").and_then(|v| v.as_str());
            let kind = params.get("kind").and_then(|v| v.as_str());
            match (
                app.store.list_inbox_items(pid.as_deref(), state, kind, 200),
                app.store.inbox_pending_count(pid.as_deref()),
            ) {
                (Ok(items), Ok(pending)) => result_frame(
                    id,
                    json!({ "projectId": pid, "items": items, "pending": pending }),
                ),
                (Err(e), _) | (_, Err(e)) => error_frame(id, &e.to_string()),
            }
        }

        "inbox/count" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match app.store.inbox_pending_count(Some(&pid)) {
                Ok(n) => result_frame(id, json!({ "projectId": pid, "pending": n })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "inbox/add" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let session_id = params.get("sessionId").and_then(|v| v.as_str());
            let kind = params
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("notice");
            let title = params.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let reason = params.get("reason").and_then(|v| v.as_str());
            let risk = params.get("risk").and_then(|v| v.as_str()).unwrap_or("low");
            let payload = params.get("payload");
            let source = params.get("source").and_then(|v| v.as_str());
            match app.store.create_inbox_item(InboxItemInput {
                project_id: &pid,
                session_id,
                kind,
                title,
                reason,
                risk,
                payload,
                source,
            }) {
                Ok(item) => result_frame(id, json!({ "item": item })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "inbox/decide" => {
            let item_id = params.get("itemId").and_then(|v| v.as_str()).unwrap_or("");
            let state = params.get("state").and_then(|v| v.as_str()).unwrap_or("");
            let by = params.get("by").and_then(|v| v.as_str()).unwrap_or("user");
            // 本地单用户应用无身份基础设施：by 为客户端自报，审计标注来源以便甄别伪造。
            let by_source = if params.get("by").and_then(|v| v.as_str()).is_some() {
                "client"
            } else {
                "default"
            };
            match crate::approval::decide(&app.store, item_id, state, by).await {
                Ok(outcome) => {
                    let mut ev = crate::audit::AuditEvent::new(None, "inbox.decide");
                    ev.detail = Some(json!({
                        "item_id": item_id,
                        "state": state,
                        "by": by,
                        "by_source": by_source,
                        "effect": outcome.effect,
                        "error": outcome.error,
                    }));
                    crate::audit::record(&app.store, ev);
                    let item = app.store.get_inbox_item(item_id).ok().flatten();
                    result_frame(
                        id,
                        json!({
                            "ok": outcome.ok,
                            "item": item,
                            "effect": outcome.effect,
                            "error": outcome.error,
                        }),
                    )
                }
                Err(e) => {
                    // 前置校验失败：条目保持 pending，本次裁定不生效。
                    let mut ev = crate::audit::AuditEvent::new(None, "inbox.decide");
                    ev.detail = Some(json!({
                        "item_id": item_id,
                        "state": "pending",
                        "by": by,
                        "by_source": by_source,
                        "error": e.to_string(),
                    }));
                    crate::audit::record(&app.store, ev);
                    error_frame(id, &format!("裁定未执行（条目保持待决）：{e}"))
                }
            }
        }

        "inbox/decide_batch" => {
            let state = params.get("state").and_then(|v| v.as_str()).unwrap_or("");
            let by = params.get("by").and_then(|v| v.as_str()).unwrap_or("user");
            // 本地单用户应用无身份基础设施：by 为客户端自报，审计标注来源以便甄别伪造。
            let by_source = if params.get("by").and_then(|v| v.as_str()).is_some() {
                "client"
            } else {
                "default"
            };
            let all_pending = params
                .get("allPending")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let mut ids: Vec<String> = params
                .get("ids")
                .and_then(|v| v.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            if all_pending {
                let pid = if params
                    .get("allProjects")
                    .and_then(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    None
                } else {
                    match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                        Ok(p) => Some(p),
                        Err(e) => return error_frame(id, &e.to_string()),
                    }
                };
                let kind = params.get("kind").and_then(|v| v.as_str());
                // 取满上限即视为可能被截断，显式报错而不是静默只裁前一批。
                match app.store.list_inbox_items(
                    pid.as_deref(),
                    Some("pending"),
                    kind,
                    ALL_PENDING_LIMIT,
                ) {
                    Ok(items) => {
                        if items.len() as i64 >= ALL_PENDING_LIMIT {
                            return error_frame(
                                id,
                                &format!(
                                    "待决条目达到批量上限 {ALL_PENDING_LIMIT}，已拒绝以免静默截断；请用 ids 指定或按 kind/projectId 分批裁定"
                                ),
                            );
                        }
                        ids.extend(items.into_iter().map(|i| i.id));
                    }
                    Err(e) => return error_frame(id, &e.to_string()),
                }
            }
            if ids.is_empty() {
                return error_frame(id, "批量裁定需要 ids 或 allPending=true");
            }
            match crate::approval::decide_batch(&app.store, &ids, state, by).await {
                Ok(outcomes) => {
                    let decided = outcomes.iter().filter(|o| o.ok).count();
                    let mut effects: Vec<Value> = Vec::new();
                    let mut items: Vec<Value> = Vec::new();
                    for outcome in &outcomes {
                        if !outcome.effect.is_null() {
                            let mut effect = outcome.effect.clone();
                            if let Some(obj) = effect.as_object_mut() {
                                obj.insert("itemId".into(), Value::String(outcome.item_id.clone()));
                            }
                            effects.push(effect);
                        }
                        items.push(json!({
                            "itemId": outcome.item_id,
                            "ok": outcome.ok,
                            "state": outcome.state,
                            "effect": outcome.effect,
                            "error": outcome.error,
                        }));
                    }
                    let mut ev = crate::audit::AuditEvent::new(None, "inbox.decide_batch");
                    ev.detail = Some(json!({
                        "requested": ids.len(),
                        "decided": decided,
                        "state": state,
                        "by": by,
                        "by_source": by_source,
                        "effects": effects,
                        "items": items,
                    }));
                    crate::audit::record(&app.store, ev);
                    result_frame(
                        id,
                        json!({
                            "ok": true,
                            "decided": decided,
                            "effects": effects,
                            "items": items,
                        }),
                    )
                }
                Err(e) => {
                    // 前置校验失败（与单条 decide 对称）：条目保持 pending，留审计痕。
                    let mut ev = crate::audit::AuditEvent::new(None, "inbox.decide_batch");
                    ev.detail = Some(json!({
                        "requested": ids.len(),
                        "decided": 0,
                        "state": state,
                        "by": by,
                        "by_source": by_source,
                        "error": e.to_string(),
                    }));
                    crate::audit::record(&app.store, ev);
                    error_frame(id, &format!("批量裁定未执行（条目保持待决）：{e}"))
                }
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
