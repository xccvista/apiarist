//! JSON-RPC 帧构造与域变更广播。

use serde_json::{json, Value};
use std::sync::Arc;

use super::*;

pub(crate) fn result_frame(id: Value, result: Value) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
}

/// 取字符串参数；缺失或非字符串时按空串（RPC 调用的统一缺省口径）。
pub(crate) fn param_str<'a>(params: &'a Value, key: &str) -> &'a str {
    params.get(key).and_then(Value::as_str).unwrap_or("")
}

/// 从 JSON-RPC 响应帧判断是否成功；无法解析时按失败处理。
pub(crate) fn reply_is_success(frame: &str) -> bool {
    serde_json::from_str::<Value>(frame)
        .ok()
        .is_some_and(|v| v.get("error").is_none() && v.get("result").is_some())
}

/// 把成功的状态变更映射成视图需要刷新的区域。
///
/// 这里只覆盖视图已有的快照刷新入口；读方法、握手、事件查询不产生领域事件。
pub(crate) fn domain_area_for_method(method: &str) -> Option<&'static str> {
    match method {
        "session/new"
        | "session/prompt"
        | "session/close"
        | "session/reopen"
        | "session/delete"
        | "session/upgrade_industry"
        | "session/mark_read" => Some("sessions"),
        "project/create" | "project/rename" | "project/archive" | "project/delete"
        | "project/select" | "project/scaffold" | "project/rebind-dir" => Some("projects"),
        "project/intake/confirm" => Some("knowledge"),
        "orchestration/chaos"
        | "orchestration/reset"
        | "orchestration/export"
        | "orchestration/task/verdict" => Some("orchestration"),
        "asset/register" | "asset/request-delete" | "asset/purge" | "asset/update" => {
            Some("assets")
        }
        "inbox/add" | "inbox/decide" | "inbox/decide_batch" => Some("inbox"),
        // 合并申请登记的是收件箱条目，刷新面就是 inbox（视图侧刷新函数已存在）。
        "worktree/merge" => Some("inbox"),
        "capability/register" | "capability/enable" | "capability/update" => Some("capabilities"),
        "settings/update" => Some("settings"),
        "industry/draft_patch"
        | "industry/publish"
        | "industry/discard"
        | "industry/bind"
        | "industry/unbind"
        | "industry/auto_follow"
        | "industry/import"
        | "industry/toolgen/preview"
        | "industry/toolgen/trial"
        | "industry/toolgen/submit"
        | "industry/stage"
        | "industry/scan" => Some("industry"),
        m if m.starts_with("knowledge/")
            && m != "knowledge/summary"
            && !m.ends_with("/list")
            && !m.ends_with("/get") =>
        {
            Some("knowledge")
        }
        _ => None,
    }
}

/// 写一条可重放的领域变更事件。失败只影响刷新及时性，不改变 RPC 结果。
pub(crate) fn emit_domain_change(app: &Arc<App>, method: &str, params: &Value) {
    let Some(area) = domain_area_for_method(method) else {
        return;
    };
    let session_id = params
        .get("sessionId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    let project_id = params
        .get("projectId")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty());
    let payload = json!({ "area": area, "method": method });
    if app
        .store
        .append_client_event(session_id, project_id, "domain.changed", true, &payload)
        .is_err()
    {
        // 事件日志是刷新辅助通道，失败不能让已经成功的业务调用报错。
    }
}

pub(crate) fn error_frame(id: Value, message: &str) -> String {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": message } })
        .to_string()
}

pub(crate) fn notification_frame(method: &str, params: Value) -> String {
    json!({ "jsonrpc": "2.0", "method": method, "params": params }).to_string()
}
