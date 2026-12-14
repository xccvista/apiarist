//! dispatch 分支：capability（第 1/1 片）。

use crate::state::CapabilityInput;
use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_capability_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "capability/list" => {
            let kind = params.get("kind").and_then(|v| v.as_str());
            let project_id = params.get("projectId").and_then(|v| v.as_str());
            let include_disabled = params
                .get("includeDisabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(true);
            match app
                .store
                .list_capabilities(kind, project_id, include_disabled)
            {
                Ok(items) => result_frame(id, json!({ "capabilities": items })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "capability/get" => {
            let kind = params.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            let cap_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let activate = params
                .get("activate")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match app.store.get_capability(kind, cap_id) {
                Ok(Some(row)) => {
                    let manifest = app.store.capability_manifest(kind, cap_id).ok().flatten();
                    // 只有在激活阶段才读取 SKILL.md 正文（FR-CAP-05：发现阶段只给字段）。
                    let skill = if activate && kind == "skill" {
                        match crate::capability::skill_dir(row.path.as_deref()) {
                            Some(dir) => match crate::capability::read_skill_document(&dir) {
                                Ok(doc) => Some(doc),
                                Err(e) => {
                                    return error_frame(id, &format!("读取 SKILL.md 失败：{e}"))
                                }
                            },
                            None => None,
                        }
                    } else {
                        None
                    };
                    if activate {
                        match app.store.touch_capability_activation(kind, cap_id) {
                            Ok(true) => {
                                let mut ev =
                                    crate::audit::AuditEvent::new(None, "capability.activate");
                                ev.detail = Some(json!({ "kind": kind, "id": cap_id }));
                                crate::audit::record(&app.store, ev);
                            }
                            Ok(false) => {
                                return error_frame(id, "能力未启用或不存在，无法激活");
                            }
                            Err(e) => return error_frame(id, &e.to_string()),
                        }
                    }
                    let row = app.store.get_capability(kind, cap_id).ok().flatten();
                    result_frame(
                        id,
                        json!({ "capability": row, "manifest": manifest, "skill": skill }),
                    )
                }
                Ok(None) => error_frame(id, &format!("能力不存在: {kind}/{cap_id}")),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "capability/update" => {
            let kind = params.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            let cap_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let version = params.get("version").and_then(|v| v.as_str());
            let description = params.get("description").and_then(|v| v.as_str());
            let scope = params
                .get("scope")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            let project_id = params.get("projectId").and_then(|v| v.as_str());
            let path = params.get("path").and_then(|v| v.as_str());
            let manifest = params
                .get("manifest")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let triggers: Vec<String> = params
                .get("triggers")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let source = params
                .get("source")
                .and_then(|v| v.as_str())
                .unwrap_or("local");
            match app.store.update_capability_manifest(CapabilityInput {
                kind,
                id: cap_id,
                name,
                version,
                description,
                scope,
                project_id,
                path,
                manifest: &manifest,
                triggers: &triggers,
                source,
            }) {
                Ok(row) => {
                    let mut ev = crate::audit::AuditEvent::new(None, "capability.update");
                    ev.detail = Some(json!({ "kind": kind, "id": cap_id }));
                    crate::audit::record(&app.store, ev);
                    result_frame(id, json!({ "capability": row }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "capability/register" => {
            let kind = params.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            let cap_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("");
            let version = params.get("version").and_then(|v| v.as_str());
            let description = params.get("description").and_then(|v| v.as_str());
            let scope = params
                .get("scope")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            let project_id = params.get("projectId").and_then(|v| v.as_str());
            let path = params.get("path").and_then(|v| v.as_str());
            let manifest = params
                .get("manifest")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let triggers: Vec<String> = params
                .get("triggers")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            let source = params
                .get("source")
                .and_then(|v| v.as_str())
                .unwrap_or("local");
            match app.store.register_capability(CapabilityInput {
                kind,
                id: cap_id,
                name,
                version,
                description,
                scope,
                project_id,
                path,
                manifest: &manifest,
                triggers: &triggers,
                source,
            }) {
                Ok(row) => {
                    let mut ev = crate::audit::AuditEvent::new(None, "capability.register");
                    ev.detail = Some(json!({ "kind": kind, "id": cap_id, "enabled": false }));
                    crate::audit::record(&app.store, ev);
                    result_frame(id, json!({ "capability": row }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "capability/enable" => {
            let kind = params.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            let cap_id = params.get("id").and_then(|v| v.as_str()).unwrap_or("");
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match app.store.set_capability_enabled(kind, cap_id, enabled) {
                Ok(true) => {
                    let mut ev = crate::audit::AuditEvent::new(None, "capability.toggle");
                    ev.detail = Some(json!({ "kind": kind, "id": cap_id, "enabled": enabled }));
                    crate::audit::record(&app.store, ev);
                    let row = app.store.get_capability(kind, cap_id).ok().flatten();
                    result_frame(id, json!({ "ok": true, "capability": row }))
                }
                Ok(false) => error_frame(id, "能力不存在或校验未通过，不能启用"),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "capability/contributions" => {
            let project_id = params.get("projectId").and_then(|v| v.as_str());
            match crate::capability::assemble(&app.store, project_id) {
                Ok(a) => result_frame(
                    id,
                    json!({
                        "commands": a.commands,
                        "views": a.views,
                        "problems": a.problems,
                        "slots": crate::capability::VIEW_SLOTS,
                    }),
                ),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
