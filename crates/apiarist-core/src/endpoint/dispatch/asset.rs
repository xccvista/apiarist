//! dispatch 分支：asset（第 1/1 片）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_asset_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "asset/list" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let state = params.get("state").and_then(|v| v.as_str());
            let kind = params.get("kind").and_then(|v| v.as_str());
            let session_id = params.get("sessionId").and_then(|v| v.as_str());
            let query = params.get("query").and_then(|v| v.as_str());
            match (
                app.store.list_assets(&pid, state, kind, session_id, query),
                app.store.asset_stats(&pid),
            ) {
                (Ok(assets), Ok(stats)) => result_frame(
                    id,
                    json!({ "projectId": pid, "assets": assets, "stats": stats }),
                ),
                (Err(e), _) | (_, Err(e)) => error_frame(id, &e.to_string()),
            }
        }

        "asset/stats" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match app.store.asset_stats(&pid) {
                Ok(stats) => result_frame(id, json!({ "stats": stats })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "asset/register" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let path = params.get("path").and_then(|v| v.as_str()).unwrap_or("");
            let session_id = params.get("sessionId").and_then(|v| v.as_str());
            let kind = params.get("kind").and_then(|v| v.as_str());
            let purpose = params.get("purpose").and_then(|v| v.as_str());
            let preserve = params
                .get("preserve")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match crate::assets::register(
                &app.store, &pid, session_id, path, kind, purpose, preserve,
            ) {
                Ok(asset) => result_frame(id, json!({ "asset": asset, "projectId": pid })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "asset/get" => {
            let aid = params.get("assetId").and_then(|v| v.as_str()).unwrap_or("");
            match crate::assets::detail(&app.store, aid) {
                Ok(detail) => result_frame(id, json!({ "detail": detail })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "asset/update" => {
            let aid = params.get("assetId").and_then(|v| v.as_str()).unwrap_or("");
            let body = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
            let editor = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("user");
            match crate::assets::update_text(&app.store, aid, body, editor) {
                Ok(asset) => result_frame(id, json!({ "asset": asset })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "asset/read" => {
            let aid = params.get("assetId").and_then(|v| v.as_str()).unwrap_or("");
            match crate::assets::read_text(&app.store, aid) {
                Ok(text) => result_frame(id, json!(text)),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "asset/save" => {
            let aid = params.get("assetId").and_then(|v| v.as_str()).unwrap_or("");
            let body = params.get("body").and_then(|v| v.as_str()).unwrap_or("");
            let expected = params
                .get("expectedHash")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let editor = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or("user");
            match crate::assets::save_text(&app.store, aid, body, editor, expected) {
                Ok(crate::assets::SaveResult::Saved {
                    asset,
                    content_hash,
                }) => result_frame(
                    id,
                    json!({ "saved": true, "asset": *asset, "contentHash": content_hash }),
                ),
                Ok(crate::assets::SaveResult::Conflict { current_hash }) => result_frame(
                    id,
                    json!({ "saved": false, "conflict": { "currentHash": current_hash } }),
                ),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "asset/request-delete" => {
            let aid = params.get("assetId").and_then(|v| v.as_str()).unwrap_or("");
            match crate::assets::request_delete(&app.store, aid) {
                Ok(item) => result_frame(id, json!({ "ok": true, "item": item })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }
        // 删除必须走审批：RPC 层强制重定向到申请流（登记高风险收件箱项，
        // 批准后由 approval::apply 执行软删除）。`force=true` 保留显式旁路
        // （如脚本自动化），旁路本身写审计。
        "asset/delete" => {
            let aid = params.get("assetId").and_then(|v| v.as_str()).unwrap_or("");
            let force = params
                .get("force")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if force {
                match crate::assets::delete(&app.store, aid) {
                    Ok(asset) => {
                        let mut ev = crate::audit::AuditEvent::new(None, "asset.delete.bypass");
                        ev.path = Some(asset.path.clone());
                        ev.detail = Some(json!({
                            "asset_id": aid,
                            "force": true,
                            "note": "RPC 显式 force 旁路审批直接软删除",
                        }));
                        crate::audit::record(&app.store, ev);
                        result_frame(id, json!({ "asset": asset, "approval": "bypassed" }))
                    }
                    Err(e) => error_frame(id, &e.to_string()),
                }
            } else {
                match crate::assets::request_delete(&app.store, aid) {
                    Ok(item) => result_frame(id, json!({ "ok": true, "item": item })),
                    Err(e) => error_frame(id, &e.to_string()),
                }
            }
        }

        "asset/preserve" | "asset/archive" | "asset/restore" | "asset/clear" => {
            let aid = params.get("assetId").and_then(|v| v.as_str()).unwrap_or("");
            let outcome = match method {
                "asset/preserve" => crate::assets::preserve(&app.store, aid),
                "asset/archive" => crate::assets::archive(&app.store, aid),
                "asset/restore" => crate::assets::restore(&app.store, aid),
                _ => crate::assets::clear(&app.store, aid),
            };
            match outcome {
                Ok(asset) => result_frame(id, json!({ "asset": asset })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "asset/purge" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match crate::assets::purge(&app.store, &pid) {
                Ok(moved) => result_frame(id, json!({ "ok": true, "moved": moved })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "asset/ref" => {
            let aid = params.get("assetId").and_then(|v| v.as_str()).unwrap_or("");
            let kind = params
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("session");
            let ref_id = params.get("refId").and_then(|v| v.as_str()).unwrap_or("");
            let note = params.get("note").and_then(|v| v.as_str());
            match crate::assets::add_ref(&app.store, aid, kind, ref_id, note) {
                Ok(asset) => result_frame(id, json!({ "ok": true, "asset": asset })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
