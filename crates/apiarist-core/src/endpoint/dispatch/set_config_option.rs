//! dispatch 分支：set_config_option（第 1/1 片）。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_set_config_option_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "set_config_option" => {
            let sid = params
                .get("sessionId")
                .and_then(|s| s.as_str())
                .unwrap_or("")
                .to_string();
            let value = params.get("value").cloned().unwrap_or(json!({}));
            // 1) 会话级模型切换（providerRef + model 同时给才生效）
            let mut model_note = String::new();
            if let (Some(ep), Some(model)) = (
                value.get("providerRef").and_then(|v| v.as_str()),
                value.get("model").and_then(|v| v.as_str()),
            ) {
                match app.models.use_for_session(&sid, ep, model) {
                    Ok(_) => model_note = format!("模型已切换为 {model}"),
                    Err(e) => return error_frame(id, &e.to_string()),
                }
            }
            // 2) 会话级参数覆盖（temperature / reasoningEffort；显式 null = 清除）
            {
                let mut o = SessionOverride::load(&app.store, &sid);
                match value.get("temperature") {
                    Some(v) if v.is_number() => o.temperature = v.as_f64(),
                    Some(v) if v.is_null() => o.temperature = None,
                    _ => {}
                }
                match value.get("reasoningEffort") {
                    Some(v) if v.is_string() => o.reasoning_effort = v.as_str().map(String::from),
                    Some(v) if v.is_null() => o.reasoning_effort = None,
                    _ => {}
                }
                if let Err(e) = o.save(&app.store, &sid) {
                    return error_frame(id, &format!("会话参数写库失败: {e}"));
                }
                let note_t = o
                    .temperature
                    .map(|t| format!("温度={t}"))
                    .unwrap_or_else(|| "温度=默认".into());
                let note_e = o
                    .reasoning_effort
                    .clone()
                    .map(|e| format!("思考={e}"))
                    .unwrap_or_else(|| "思考=默认".into());
                let _ = model_note;
                result_frame(
                    id,
                    json!({ "ok": true, "config": format!("{model_note}；{note_t}；{note_e}") }),
                )
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
