//! dispatch 分支：settings（第 1/1 片）。

use serde_json::Value;
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_settings_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "settings/get" => match crate::settings::effective(&app.store) {
            Ok(v) => result_frame(id, v),
            Err(e) => error_frame(id, &e.to_string()),
        },

        "settings/update" => {
            let patch = params
                .get("values")
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            // 本地单用户应用无身份基础设施：author 为客户端自报，审计标注来源（缺口 #4）。
            let (author, author_source) = match params.get("author").and_then(|v| v.as_str()) {
                Some(a) => (a, "client"),
                None => ("user", "default"),
            };
            match crate::settings::update(&app.store, &patch, author, author_source) {
                Ok(v) => result_frame(id, v),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
