//! dispatch 分支：orchestration/roles——角色绑定读写，校验/落库/审计全在 crate::settings_roles，这里只透传。

use serde_json::Value;
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_orchestration_roles(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "orchestration/roles/get" => match crate::settings_roles::get(&app.store) {
            Ok(v) => result_frame(id, v),
            Err(e) => error_frame(id, &e.to_string()),
        },

        "orchestration/roles/set" => {
            let bindings = params.get("bindings").cloned().unwrap_or(Value::Null);
            // 本地单用户应用无身份基础设施：author 为客户端自报，审计标注来源（缺口 #4 同类）。
            let (author, author_source) = match params.get("author").and_then(|v| v.as_str()) {
                Some(a) => (a, "client"),
                None => ("user", "default"),
            };
            match crate::settings_roles::set(&app.store, &bindings, author, author_source) {
                Ok(()) => match crate::settings_roles::get(&app.store) {
                    Ok(v) => result_frame(id, v),
                    Err(e) => error_frame(id, &e.to_string()),
                },
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/roles/list"
        | "orchestration/roles/create"
        | "orchestration/roles/copy"
        | "orchestration/roles/update"
        | "orchestration/roles/disable"
        | "orchestration/roles/enable" => {
            match crate::project_roles::call(&app.store, method, params) {
                Ok(v) => result_frame(id, v),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
