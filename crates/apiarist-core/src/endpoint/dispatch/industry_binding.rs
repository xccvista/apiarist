//! dispatch 分支：industry pack 绑定与交换（bind/unbind/auto_follow/scan/import/export）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_industry_binding(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "industry/bind" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let pack_id = params.get("packId").and_then(|v| v.as_str()).unwrap_or("");
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            match crate::industry::bind(&app.store, &pid, pack_id, author) {
                Ok(_) => {
                    if let Err(e) =
                        crate::project_dir::export_pack_snapshot(&app.store, &pid, pack_id)
                    {
                        log::warn!("export pack snapshot failed: {e}");
                    }
                    result_frame(
                        id,
                        json!({ "ok": true, "projectId": pid, "packId": pack_id }),
                    )
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "industry/unbind" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            match crate::industry::unbind(&app.store, &pid, author) {
                Ok(_) => result_frame(id, json!({ "ok": true, "projectId": pid })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "industry/auto_follow" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match params.get("enabled").and_then(|v| v.as_bool()) {
                Some(enabled) => {
                    let author = params
                        .get("author")
                        .and_then(|v| v.as_str())
                        .unwrap_or("user");
                    match crate::industry::set_auto_follow(&app.store, &pid, enabled, author) {
                        Ok(v) => {
                            result_frame(id, json!({ "ok": true, "projectId": pid, "enabled": v }))
                        }
                        Err(e) => error_frame(id, &e.to_string()),
                    }
                }
                None => match crate::industry::auto_follow_enabled(&app.store, &pid) {
                    Ok(v) => result_frame(id, json!({ "projectId": pid, "enabled": v })),
                    Err(e) => error_frame(id, &e.to_string()),
                },
            }
        }

        "industry/import" => {
            let Some(packs) = params.get("packs").and_then(|v| v.as_array()).cloned() else {
                return error_frame(id, "packs 必须是数组");
            };
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            let confirm = params
                .get("confirm")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match crate::industry::preview_import(&app.store, &packs) {
                Ok(report) if !confirm => {
                    result_frame(id, json!({ "report": report, "applied": null }))
                }
                Ok(_) => match crate::industry::apply_import(&app.store, &packs, author) {
                    Ok(summary) => {
                        let report = crate::industry::preview_import(&app.store, &packs);
                        result_frame(
                            id,
                            json!({
                                "report": report.ok(),
                                "applied": summary,
                            }),
                        )
                    }
                    Err(e) => error_frame(id, &e.to_string()),
                },
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "industry/scan" => {
            let dir = params.get("dir").and_then(|v| v.as_str()).unwrap_or("");
            if dir.trim().is_empty() {
                return error_frame(id, "dir 不能为空");
            }
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            let confirm = params
                .get("confirm")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if confirm {
                match crate::industry::scan_import(&app.store, dir, author) {
                    Ok((report, summary)) => {
                        result_frame(id, json!({ "report": report, "applied": summary }))
                    }
                    Err(e) => error_frame(id, &e.to_string()),
                }
            } else {
                match crate::industry::scan_dir(&app.store, dir) {
                    Ok(report) => result_frame(id, json!({ "report": report, "applied": null })),
                    Err(e) => error_frame(id, &e.to_string()),
                }
            }
        }

        "industry/export" => match crate::industry::export(&app.store) {
            Ok(packs) => result_frame(id, json!({ "packs": packs })),
            Err(e) => error_frame(id, &e.to_string()),
        },

        _ => UNHANDLED.to_string(),
    }
}
