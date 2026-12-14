//! dispatch 分支：industry pack 管理（list/get/register/edit/patch/contract/stage/draft_patch/publish/discard/delete/restore + toolgen 预览/提交/试用）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_industry_pack(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "industry/contract" => result_frame(id, json!({ "contract": crate::industry::contract() })),

        "industry/list" => {
            let include_deleted = params
                .get("includeDeleted")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match app.store.list_industry_packs(include_deleted) {
                Ok(packs) => result_frame(id, json!({ "packs": packs })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "industry/get" => {
            let pack_id = params.get("packId").and_then(|v| v.as_str()).unwrap_or("");
            match crate::industry::detail(&app.store, pack_id) {
                Ok(detail) => result_frame(id, detail),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }
        "industry/register" | "industry/edit" => {
            let data = params
                .get("data")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            let note = params.get("note").and_then(|v| v.as_str());
            if method == "industry/register" {
                match crate::industry::register(&app.store, &data, author, note) {
                    Ok(pack) => result_frame(id, json!({ "pack": pack })),
                    Err(e) => error_frame(id, &e.to_string()),
                }
            } else {
                let pack_id = params.get("packId").and_then(|v| v.as_str()).unwrap_or("");
                match crate::industry::edit(&app.store, pack_id, &data, author, note) {
                    Ok(draft) => result_frame(id, json!({ "draft": draft })),
                    Err(e) => error_frame(id, &e.to_string()),
                }
            }
        }

        "industry/draft_patch" => {
            let pack_id = params.get("packId").and_then(|v| v.as_str()).unwrap_or("");
            let pointer = params.get("pointer").and_then(|v| v.as_str()).unwrap_or("");
            let value = params
                .get("value")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            match crate::industry::patch_draft(&app.store, pack_id, pointer, &value, author) {
                Ok(draft) => result_frame(id, json!({ "draft": draft })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "industry/publish" => {
            let pack_id = params.get("packId").and_then(|v| v.as_str()).unwrap_or("");
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            let note = params.get("note").and_then(|v| v.as_str());
            match crate::industry::publish(&app.store, pack_id, author, note) {
                Ok(revision) => result_frame(id, json!({ "revision": revision })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "industry/toolgen/preview" => {
            let pack_id = params.get("packId").and_then(|v| v.as_str()).unwrap_or("");
            let detail = match crate::industry::detail(&app.store, pack_id) {
                Ok(d) => d,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let data = detail
                .get("draft")
                .and_then(|d| d.get("data"))
                .cloned()
                .or_else(|| detail.get("revision").and_then(|d| d.get("data")).cloned())
                .unwrap_or(Value::Null);
            let tools = crate::industry::toolgen_tools(&data);
            let errors = crate::industry::validate(&data);
            result_frame(id, json!({ "tools": tools, "errors": errors }))
        }

        "industry/toolgen/trial" => {
            let pack_id = params.get("packId").and_then(|v| v.as_str()).unwrap_or("");
            let tool_id = params.get("toolId").and_then(|v| v.as_str()).unwrap_or("");
            let input = params.get("input").and_then(|v| v.as_str()).unwrap_or("");
            let confirm_host = params
                .get("confirmHost")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            let detail = match crate::industry::detail(&app.store, pack_id) {
                Ok(d) => d,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let data = detail
                .get("draft")
                .and_then(|d| d.get("data"))
                .cloned()
                .or_else(|| detail.get("revision").and_then(|d| d.get("data")).cloned())
                .unwrap_or(Value::Null);
            let tools = crate::industry::toolgen_tools(&data);
            let Some(tool) = tools
                .iter()
                .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(tool_id))
            else {
                return error_frame(id, &format!("检查工具不存在: {tool_id}"));
            };
            let cmd = tool.get("command").and_then(|v| v.as_str()).unwrap_or("");
            let args: Vec<String> = tool
                .get("args")
                .and_then(|v| v.as_array())
                .map(|items| {
                    items
                        .iter()
                        .map(|a| a.as_str().unwrap_or("").replace("{input}", input))
                        .collect()
                })
                .unwrap_or_default();
            let timeout_ms = tool
                .get("timeoutMs")
                .and_then(|v| v.as_u64())
                .unwrap_or(30_000)
                .clamp(1_000, 120_000);
            let outcome = match crate::sandbox::run(
                cmd,
                &args,
                std::time::Duration::from_millis(timeout_ms),
                confirm_host,
            )
            .await
            {
                Ok(o) => o,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let mut ev = crate::audit::AuditEvent::new(None, "checker.trial");
            ev.detail = Some(json!({
                "pack_id": pack_id,
                "tool_id": tool_id,
                "exit": outcome.exit,
                "isolated": outcome.isolated,
                "mechanism": outcome.mechanism,
            }));
            crate::audit::record(&app.store, ev);
            result_frame(id, json!({ "outcome": outcome }))
        }

        "industry/toolgen/submit" => {
            let pack_id = params.get("packId").and_then(|v| v.as_str()).unwrap_or("");
            let tool_id = params.get("toolId").and_then(|v| v.as_str()).unwrap_or("");
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            // 只登记人工批准申请，不直接写草稿（FR-IND-29）。
            match crate::approval::request_checker_approve(&app.store, &pid, pack_id, tool_id) {
                Ok(item) => result_frame(
                    id,
                    json!({ "ok": true, "pending": true, "inboxItemId": item.id }),
                ),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "industry/stage" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match crate::industry::stage_advance(&app.store, &pid, "read") {
                Ok(mut v) => {
                    v["projectId"] = json!(pid);
                    result_frame(id, v)
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "industry/discard" => {
            let pack_id = params.get("packId").and_then(|v| v.as_str()).unwrap_or("");
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            match crate::industry::discard(&app.store, pack_id, author) {
                Ok(removed) => result_frame(id, json!({ "ok": true, "discarded": removed })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }
        "industry/delete" | "industry/restore" => {
            let pack_id = params.get("packId").and_then(|v| v.as_str()).unwrap_or("");
            let author = params
                .get("author")
                .and_then(|v| v.as_str())
                .unwrap_or("user");
            let deleted = method == "industry/delete";
            match crate::industry::set_deleted(&app.store, pack_id, deleted, author) {
                Ok(_) => result_frame(id, json!({ "ok": true, "deleted": deleted })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
