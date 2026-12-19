use crate::{
    endpoint::{error_frame, result_frame},
    knowledge::reader,
    state::Store,
};
use serde_json::Value;

pub(super) fn dispatch_reader(
    store: &Store,
    method: &str,
    params: &Value,
    id: Value,
) -> Option<String> {
    match method {
        "knowledge/scope/get" | "knowledge/scope/set" => Some(
            match crate::knowledge::delivery::scope::call(store, method, params) {
                Ok(v) => result_frame(id, v),
                Err(_) => error_frame(
                    id,
                    "编排知识授权不可用，请核对项目、版本、接收端和任务后重读",
                ),
            },
        ),
        "knowledge/binding/get" | "knowledge/binding/set" => Some(
            match crate::knowledge::delivery::binding(store, method, params) {
                Ok(v) => result_frame(id, v),
                Err(_) => error_frame(id, "知识绑定不可用，请核对会话、权限和版本后重读"),
            },
        ),
        "knowledge/reader/get" | "knowledge/reader/change" | "knowledge/reader/publish" => {
            Some(match reader::call(store, method, params) {
                Ok(v) => result_frame(id, v),
                Err(e) => error_frame(id, &e.to_string()),
            })
        }
        _ => None,
    }
}
