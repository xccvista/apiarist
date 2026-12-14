//! dispatch 分支：session 配置（auth_mode、profile）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_session_settings(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "session/auth_mode" => {
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            match params.get("mode").and_then(|v| v.as_str()) {
                Some(mode) => match app.store.set_session_auth_mode(sid, mode) {
                    Ok(_) => {
                        let mut ev = crate::audit::AuditEvent::new(
                            Some(sid.to_string()),
                            "session.auth_mode",
                        );
                        ev.detail = Some(json!({ "mode": mode }));
                        crate::audit::record(&app.store, ev);
                        result_frame(id, json!({ "ok": true, "authMode": mode }))
                    }
                    Err(e) => error_frame(id, &e.to_string()),
                },
                None => {
                    let mode = app
                        .store
                        .session_auth_mode(sid)
                        .unwrap_or_else(|_| "memory".into());
                    result_frame(id, json!({ "authMode": mode }))
                }
            }
        }

        "session/profile" => {
            let sid = params
                .get("sessionId")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let sess = match app.store.get_session(sid) {
                Ok(Some(s)) => s,
                Ok(None) => return error_frame(id, &format!("会话不存在: {sid}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let Some(ep_id) = sess.provider_ref.clone() else {
                return result_frame(id, json!({ "ok": false, "detail": "该会话未绑定模型端点" }));
            };
            let endpoint = match app.models.get(&ep_id) {
                Ok(e) => e,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let api_key = app.models.api_key(&endpoint).ok().flatten();
            // 档位按 (端点, 模型) 解析，与首轮对话同口径。
            let model = sess.model.clone().unwrap_or_else(|| "default".to_string());
            let profile = app
                .runtime
                .profile(&ep_id, &model, &endpoint.base_url, api_key.as_deref())
                .await;
            let ov = SessionOverride::load(&app.store, sid);
            // 用户请求值 → 实际发出的值（可能被档位归一化 / 注入默认值）
            let requested = ov.reasoning_effort.clone();
            let effective = match &requested {
                Some(v) => profile.normalize_effort(v),
                None => profile.default_effort().map(String::from),
            };
            result_frame(
                id,
                json!({
                    "ok": true,
                    "endpoint": ep_id,
                    "model": sess.model.clone().unwrap_or_else(|| "default".into()),
                    "profile": profile.label(),
                    "effortRequested": requested,
                    "effortEffective": effective,
                    "maxTokens": app.config.max_tokens.max(profile.min_max_tokens()),
                    "authMode": app.store.session_auth_mode(sid).unwrap_or_else(|_| "memory".into()),
                    "note": match (&requested, &effective) {
                        (Some(req), Some(eff)) if !req.eq_ignore_ascii_case(eff) =>
                            format!("该端点模板不接受 {req}，实际按 {eff} 生效"),
                        _ => String::new(),
                    },
                }),
            )
        }

        _ => UNHANDLED.to_string(),
    }
}
