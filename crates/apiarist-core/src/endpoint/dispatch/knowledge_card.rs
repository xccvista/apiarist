//! dispatch 分支：knowledge 卡片（card/create、card/decide、pending/list）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_knowledge_card(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "knowledge/card/create" => {
            let snapshot_id = params
                .get("snapshotId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let title = params.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let body = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
            let status = params
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("draft");
            let provenance = params.get("provenance");
            if let Some(project) = params.get("projectId").filter(|v| !v.is_null()) {
                match app.store.get_kn_snapshot(snapshot_id) {
                    Ok(Some(s)) if project.as_str() == Some(s.project_id.as_str()) => {}
                    Ok(_) => return error_frame(id, "快照不存在或不属于该项目"),
                    Err(e) => return error_frame(id, &e.to_string()),
                }
            }
            match crate::knowledge::add_card(
                &app.store,
                snapshot_id,
                title,
                body,
                status,
                provenance,
            ) {
                Ok(card) => {
                    let deep_link = app
                        .store
                        .get_kn_snapshot(&card.snapshot_id)
                        .ok()
                        .flatten()
                        .map(|snap| {
                            crate::knowledge::card_link(
                                &snap.project_id,
                                &snap.spec_id,
                                &snap.id,
                                &card.id,
                            )
                        });
                    result_frame(id, json!({ "card": card, "deepLink": deep_link }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "knowledge/pending/list" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let spec_id = params.get("specId").and_then(|v| v.as_str());
            match crate::knowledge::pending(&app.store, &pid, spec_id) {
                Ok(items) => {
                    let items: Vec<serde_json::Value> = items
                        .into_iter()
                        .map(|item| {
                            let link = crate::knowledge::card_link(
                                &item.project_id,
                                &item.spec_id,
                                &item.snapshot_id,
                                &item.id,
                            );
                            let mut v = json!(item);
                            v["deepLink"] = json!(link);
                            v
                        })
                        .collect();
                    result_frame(
                        id,
                        json!({ "projectId": pid, "specId": spec_id, "items": items }),
                    )
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "knowledge/card/decide" => {
            let card_id = params.get("cardId").and_then(|v| v.as_str()).unwrap_or("");
            let status = params.get("status").and_then(|v| v.as_str()).unwrap_or("");
            match crate::knowledge::decide_card(&app.store, card_id, status) {
                Ok(card) => {
                    let deep_link = app
                        .store
                        .get_kn_snapshot(&card.snapshot_id)
                        .ok()
                        .flatten()
                        .map(|snap| {
                            crate::knowledge::card_link(
                                &snap.project_id,
                                &snap.spec_id,
                                &snap.id,
                                &card.id,
                            )
                        });
                    result_frame(id, json!({ "card": card, "deepLink": deep_link }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
