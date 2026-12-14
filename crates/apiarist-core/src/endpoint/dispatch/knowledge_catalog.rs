//! dispatch 分支：knowledge 目录（spec/source/snapshot 的 list/get/create/update/lock/revoke + summary）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_knowledge_catalog(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "knowledge/summary" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match crate::knowledge::summary(&app.store, &pid) {
                Ok(summary) => result_frame(id, json!({ "summary": summary })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "knowledge/spec/create" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            match app.store.create_spec(&pid, name) {
                Ok(spec) => {
                    let mut ev = crate::audit::AuditEvent::new(None, "knowledge.spec.create");
                    ev.detail = Some(json!({
                        "project_id": pid,
                        "spec_id": spec.id,
                        "name": spec.name,
                    }));
                    crate::audit::record(&app.store, ev);
                    result_frame(id, json!({ "spec": spec }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "knowledge/spec/list" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match app.store.list_specs(&pid) {
                Ok(specs) => result_frame(id, json!({ "projectId": pid, "specs": specs })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "knowledge/source/create" => {
            let spec_id = params.get("specId").and_then(|v| v.as_str()).unwrap_or("");
            // 项目归属以需求为准，避免客户端传错项目串数据（G2）。
            let pid = match app.store.get_spec(spec_id) {
                Ok(Some(spec)) => spec.project_id,
                Ok(None) => return error_frame(id, &format!("需求不存在: {spec_id}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let path = params.get("path").and_then(|v| v.as_str());
            let body = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
            match crate::knowledge::create_source(&app.store, &pid, spec_id, name, path, body) {
                Ok(source) => result_frame(id, json!({ "source": source })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "knowledge/source/update" => {
            let sid = params
                .get("sourceId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let body = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
            // 编辑者用于写意图仲裁：视图传当前会话，CLI / 其他调用方回退到 user。
            let editor = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("user");
            match crate::knowledge::save_source(&app.store, sid, body, editor) {
                Ok(source) => result_frame(id, json!({ "source": source })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "knowledge/source/list" => {
            let spec_id = params.get("specId").and_then(|v| v.as_str()).unwrap_or("");
            match app.store.list_kn_sources(spec_id) {
                Ok(sources) => result_frame(id, json!({ "specId": spec_id, "sources": sources })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "knowledge/snapshot/lock" => {
            let spec_id = params.get("specId").and_then(|v| v.as_str()).unwrap_or("");
            let spec = match app.store.get_spec(spec_id) {
                Ok(Some(s)) => s,
                Ok(None) => return error_frame(id, &format!("需求不存在: {spec_id}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            let note = params.get("note").and_then(|v| v.as_str());
            let regenerate = params
                .get("regenerate")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match crate::knowledge::lock(
                &app.store,
                &spec.project_id,
                spec_id,
                author,
                note,
                regenerate,
            ) {
                Ok(snapshot) => result_frame(id, json!({ "snapshot": snapshot })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "knowledge/snapshot/revoke" => {
            let snapshot_id = params
                .get("snapshotId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let note = params.get("note").and_then(|v| v.as_str());
            match crate::knowledge::revoke(&app.store, snapshot_id, note) {
                Ok(snapshot) => result_frame(id, json!({ "snapshot": snapshot })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "knowledge/snapshot/list" => {
            let spec_id = params.get("specId").and_then(|v| v.as_str());
            let pid = match spec_id {
                Some(sid) => match app.store.get_spec(sid) {
                    Ok(Some(spec)) => spec.project_id,
                    Ok(None) => return error_frame(id, &format!("需求不存在: {sid}")),
                    Err(e) => return error_frame(id, &e.to_string()),
                },
                None => {
                    match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                        Ok(p) => p,
                        Err(e) => return error_frame(id, &e.to_string()),
                    }
                }
            };
            match app.store.list_kn_snapshots(&pid, spec_id) {
                Ok(snapshots) => {
                    let items: Vec<serde_json::Value> = snapshots
                        .into_iter()
                        .map(|snap| {
                            let link = crate::knowledge::snapshot_link(
                                &snap.project_id,
                                &snap.spec_id,
                                &snap.id,
                            );
                            let mut v = json!(snap);
                            v["deepLink"] = json!(link);
                            v
                        })
                        .collect();
                    result_frame(id, json!({ "projectId": pid, "snapshots": items }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "knowledge/snapshot/get" => {
            let snapshot_id = params
                .get("snapshotId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match (
                app.store.get_kn_snapshot(snapshot_id),
                app.store.list_kn_snapshot_docs(snapshot_id),
                app.store.list_kn_cards(snapshot_id),
            ) {
                (Ok(Some(snapshot)), Ok(docs), Ok(cards)) => {
                    let deep_link = crate::knowledge::snapshot_link(
                        &snapshot.project_id,
                        &snapshot.spec_id,
                        &snapshot.id,
                    );
                    let cards: Vec<serde_json::Value> = cards
                        .into_iter()
                        .map(|card| {
                            let link = crate::knowledge::card_link(
                                &snapshot.project_id,
                                &snapshot.spec_id,
                                &snapshot.id,
                                &card.id,
                            );
                            let mut v = json!(card);
                            v["deepLink"] = json!(link);
                            v
                        })
                        .collect();
                    result_frame(
                        id,
                        json!({
                            "snapshot": snapshot,
                            "docs": docs,
                            "cards": cards,
                            "deepLink": deep_link,
                        }),
                    )
                }
                (Ok(None), _, _) => error_frame(id, &format!("快照不存在: {snapshot_id}")),
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
