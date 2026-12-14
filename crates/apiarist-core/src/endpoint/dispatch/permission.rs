//! dispatch 分支：permission（第 1/1 片）。

use serde_json::{json, Value};
use std::sync::Arc;

use crate::permission::{self};

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_permission_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "permission/reply" => {
            let rid = params
                .get("requestId")
                .and_then(|s| s.as_str())
                .unwrap_or("");
            let decision = params
                .get("decision")
                .and_then(|s| s.as_str())
                .and_then(permission::Decision::parse);
            match decision {
                Some(d) => match app.broker.reply(rid, d) {
                    Ok(_) => result_frame(id, json!({ "ok": true })),
                    Err(e) => error_frame(id, &e.to_string()),
                },
                None => error_frame(id, "decision 取值：allow_once | allow_session | deny"),
            }
        }

        "permission/list" => {
            let sid = params.get("sessionId").and_then(|v| v.as_str());
            let include_revoked = params
                .get("includeRevoked")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            result_frame(
                id,
                json!({
                    "grants": app.broker.list_grants(sid, include_revoked),
                    "crossRestart": app.broker.cross_restart(),
                }),
            )
        }

        "permission/revoke" => {
            let gid = params.get("grantId").and_then(|v| v.as_str());
            let sid = params.get("sessionId").and_then(|v| v.as_str());
            let kind = params.get("kind").and_then(|v| v.as_str());
            let server = params.get("server").and_then(|v| v.as_str());
            let tool = params.get("tool").and_then(|v| v.as_str());
            let reason = params.get("reason").and_then(|v| v.as_str());
            if gid.is_none()
                && sid.is_none()
                && kind.is_none()
                && server.is_none()
                && tool.is_none()
            {
                return error_frame(
                    id,
                    "permission/revoke 至少需要 grantId / sessionId / kind / server / tool 之一",
                );
            }
            let n = app
                .broker
                .revoke_grants(gid, sid, kind, server, tool, reason);
            result_frame(id, json!({ "revoked": n }))
        }

        "permission/requests" => {
            let state = params.get("state").and_then(|v| v.as_str());
            result_frame(id, json!({ "requests": app.broker.list_requests(state) }))
        }

        _ => UNHANDLED.to_string(),
    }
}
