//! dispatch 分支：_apiarist（第 1/1 片）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_apiarist_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "_apiarist/config/reload" => match crate::server::reload::reload(app).await {
            Ok(result) => result_frame(id, result),
            Err(e) => error_frame(id, &e.to_string()),
        },
        "_apiarist/session/project" => {
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let pid = params
                .get("projectId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let pid = match resolve_project(app, Some(pid)) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match app.store.set_session_project(sid, &pid) {
                Ok(_) => result_frame(id, json!({ "ok": true, "projectId": pid })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "_apiarist/model/list" => {
            let since = params.get("sinceRevision").and_then(Value::as_i64);
            match app.models.catalog_snapshot_json(since) {
                Ok(snapshot) => result_frame(id, snapshot),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "_apiarist/model/add" => {
            let endpoint_id = params
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("default")
                .to_string();
            let name = params
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or(&endpoint_id)
                .to_string();
            let base_url = params
                .get("baseUrl")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let api_key = params
                .get("apiKey")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string());
            let models: Vec<String> = params
                .get("models")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|m| m.as_str().map(|s| s.to_string()))
                        .collect()
                })
                .unwrap_or_default();
            let make_default = params
                .get("makeDefault")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            if base_url.is_empty() {
                return error_frame(id, "baseUrl 不能为空");
            }
            match app.models.upsert(
                &endpoint_id,
                &name,
                &base_url,
                api_key.as_deref(),
                &models,
                make_default,
            ) {
                Ok(ep) => {
                    // 手工登记的模型清单直接种进目录（没有 /models 可拉时的声明式来源）。
                    if !models.is_empty() {
                        let descriptors: Vec<crate::provider::ModelDescriptor> = models
                            .iter()
                            .map(|m| crate::provider::ModelDescriptor::from_id(m))
                            .collect();
                        if let Err(e) = app.models.reconcile_descriptors(&endpoint_id, &descriptors)
                        {
                            log::warn!("端点 {endpoint_id} 目录登记失败: {e}");
                        }
                    }
                    result_frame(id, json!({ "endpoint": ep }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "_apiarist/model/use" => {
            let sid = params
                .get("sessionId")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let endpoint_id = params
                .get("endpointId")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let model = params
                .get("model")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            match app.models.use_for_session(&sid, &endpoint_id, &model) {
                Ok(ep) => {
                    result_frame(id, json!({ "ok": true, "endpoint": ep.id, "model": model }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "_apiarist/model/default" => {
            let endpoint_id = params
                .get("endpointId")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            match app.models.set_default(&endpoint_id) {
                Ok(_) => result_frame(id, json!({ "ok": true })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "_apiarist/model/check" => {
            let endpoint_id = params
                .get("endpointId")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            match app.models.check(&endpoint_id).await {
                Ok(report) => result_frame(id, json!(report)),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "_apiarist/session/rename" => {
            let sid = params
                .get("sessionId")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let name = params
                .get("name")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            match app.store.rename_session(&sid, &name) {
                Ok(_) => result_frame(id, json!({ "ok": true })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "_apiarist/session/workspace" => {
            let sid = params
                .get("sessionId")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            let dir = params
                .get("workingDir")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            let sess = match app.store.get_session(sid) {
                Ok(Some(s)) => s,
                Ok(None) => return error_frame(id, &format!("会话不存在: {sid}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match assign_working_dir(app, &sess, Some(dir)) {
                Ok(s) => result_frame(id, json!({ "ok": true, "workingDir": s.working_dir })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "_apiarist/mcp/list" => result_frame(id, app.mcp.status_json()),

        "_apiarist/mcp/reload" => {
            let name = params.get("name").and_then(|s| s.as_str());
            result_frame(id, app.mcp.reload(name).await)
        }

        "_apiarist/mcp/enable" => {
            let name = params.get("name").and_then(|s| s.as_str()).unwrap_or("");
            let enabled = params
                .get("enabled")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match app.mcp.enable(name, enabled).await {
                Ok(v) => result_frame(id, v),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
