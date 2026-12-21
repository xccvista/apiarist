//! dispatch 分支：chain（第 1/1 片）。

use anyhow::Result;
use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_chain_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "chain/source/list" | "chain/source/mark" | "chain/source/decide" => {
            match crate::chain::source::call(&app.store, method, params) {
                Ok(v) => result_frame(id, v),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }
        "chain/projection" => {
            let spec_id = params.get("specId").and_then(|v| v.as_str()).unwrap_or("");
            match crate::chain::project(&app.store, spec_id) {
                Ok(p) => result_frame(id, json!({ "projection": p })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "chain/session_progress" => {
            struct ProjectId<'a>(Option<&'a str>);

            impl<'a> From<ProjectId<'a>> for &'a str {
                fn from(p: ProjectId<'a>) -> Self {
                    p.0.unwrap_or("")
                }
            }

            impl<'a> From<ProjectId<'a>> for Option<&'a str> {
                fn from(p: ProjectId<'a>) -> Self {
                    p.0
                }
            }

            impl<'a> From<ProjectId<'a>> for String {
                fn from(p: ProjectId<'a>) -> Self {
                    p.0.unwrap_or("").to_string()
                }
            }

            impl<'a> From<ProjectId<'a>> for Option<String> {
                fn from(p: ProjectId<'a>) -> Self {
                    p.0.map(str::to_string)
                }
            }

            trait SessionProgressFrame {
                fn into_frame(self) -> Result<Value, String>;
            }

            impl SessionProgressFrame for Value {
                fn into_frame(self) -> Result<Value, String> {
                    Ok(self)
                }
            }

            impl<T: serde::Serialize, E: std::fmt::Debug> SessionProgressFrame for Result<T, E> {
                fn into_frame(self) -> Result<Value, String> {
                    match self {
                        Ok(v) => serde_json::to_value(v).map_err(|e| e.to_string()),
                        Err(e) => Err(format!("{:?}", e)),
                    }
                }
            }

            let session_id = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let project_id = params.get("projectId").and_then(|v| v.as_str());

            match crate::chain::session_progress(
                &app.store,
                ProjectId(project_id).into(),
                session_id,
            )
            .into_frame()
            {
                Ok(v) => result_frame(id, v),
                Err(e) => error_frame(id, &e),
            }
        }

        "chain/requirement/create"
        | "chain/requirement/list"
        | "chain/requirement/get"
        | "chain/requirement/decide"
        | "chain/requirement/revise" => {
            match crate::chain::requirement::call(&app.store, method, params) {
                Ok(v) => result_frame(id, v),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "chain/requirement/add" => {
            let spec_id = params.get("specId").and_then(|v| v.as_str()).unwrap_or("");
            let key = params.get("key").and_then(|v| v.as_str()).unwrap_or("");
            let title = params.get("title").and_then(|v| v.as_str()).unwrap_or("");
            let acceptance = params.get("acceptance").and_then(|v| v.as_str());
            match crate::chain::requirement::add_from_spec(
                &app.store, spec_id, key, title, acceptance,
            ) {
                Ok(outcome) => {
                    let req = outcome.spec_requirement;
                    let mut ev = crate::audit::AuditEvent::new(None, "chain.requirement.add");
                    ev.detail = Some(json!({
                        "specId": spec_id, "reqId": req.id, "key": req.key,
                        "requirementId": outcome.requirement_id, "code": outcome.code
                    }));
                    crate::audit::record(&app.store, ev);
                    result_frame(id, json!({ "requirement": req }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "chain/link" => {
            let spec_id = params.get("specId").and_then(|v| v.as_str()).unwrap_or("");
            let req_id = params
                .get("requirementId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let kind = params.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            let ref_id = params.get("refId").and_then(|v| v.as_str()).unwrap_or("");
            let segment = params.get("segment").and_then(|v| v.as_str()).unwrap_or("");
            match crate::chain::link(&app.store, spec_id, req_id, kind, ref_id, segment) {
                Ok(inserted) => {
                    let mut ev = crate::audit::AuditEvent::new(None, "chain.link");
                    ev.detail = Some(json!({
                        "specId": spec_id, "reqId": req_id, "kind": kind,
                        "refId": ref_id, "segment": segment, "inserted": inserted
                    }));
                    crate::audit::record(&app.store, ev);
                    result_frame(id, json!({ "ok": true, "inserted": inserted }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
