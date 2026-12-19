//! 对外输出归一化：脱敏（不返回地址 / 密钥 / 内部哈希）与受控截断。

use serde_json::{json, Map, Value};

#[derive(Debug, Clone)]
pub(super) struct EndpointInfo {
    pub id: String,
    pub name: String,
    pub models: Vec<String>,
    pub is_default: bool,
}

#[derive(Debug, Clone)]
pub(super) struct RoleInfo {
    pub role: String,
    pub model: String,
}

pub(super) fn project_view(p: &Value) -> Value {
    json!({
        "projectId": p["id"].as_str().unwrap_or(""),
        "name": p["name"].as_str().unwrap_or(""),
        "status": p["status"].as_str().unwrap_or(""),
        "industry": p["industry"].as_str().unwrap_or(""),
        "industryRev": p["industry_rev"].as_i64().unwrap_or(0),
    })
}

pub(super) fn parse_endpoints(list_result: &Value) -> Vec<EndpointInfo> {
    list_result["endpoints"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let id = row["id"].as_str()?.to_string();
                    let models = row["models"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|m| m.as_str().map(str::to_string))
                                .collect()
                        })
                        .unwrap_or_default();
                    Some(EndpointInfo {
                        name: row["name"].as_str().unwrap_or(&id).to_string(),
                        id,
                        models,
                        is_default: row["is_default"].as_bool().unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn parse_roles(get_result: &Value) -> Vec<RoleInfo> {
    get_result["roles"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    Some(RoleInfo {
                        role: row["role"].as_str()?.to_string(),
                        model: row["model"].as_str().unwrap_or("").to_string(),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn models_view(
    endpoints: &[EndpointInfo],
    local_ids: &[String],
    visible_ids: &[String],
) -> Value {
    let is_local = |id: &str| local_ids.iter().any(|l| l == id);
    let visible = |id: &str| visible_ids.is_empty() || visible_ids.iter().any(|v| v == id);
    let endpoints: Vec<&EndpointInfo> = endpoints.iter().filter(|e| visible(&e.id)).collect();
    let items: Vec<Value> = endpoints
        .iter()
        .map(|e| {
            json!({
                "endpointId": e.id,
                "name": e.name,
                "models": e.models,
                "isDefault": e.is_default,
                "local": is_local(&e.id),
            })
        })
        .collect();
    let default = endpoints.iter().find(|e| e.is_default);
    json!({
        "endpoints": items,
        "defaultEndpointId": default.map(|e| e.id.clone()),
        "localOnlyReady": default.is_some_and(|e| is_local(&e.id)),
        "filtered": !visible_ids.is_empty(),
    })
}

pub(super) fn is_terminal(status: &str) -> bool {
    matches!(status, "verified" | "failed" | "cancelled" | "skipped")
}

/// 非终态里需要本地人工介入的状态。外部 Agent 看到它应立即停下并向用户报告，
/// 而不是继续等待或重试。
fn waiting_for(status: &str) -> Option<&'static str> {
    match status {
        "awaiting" => Some("approval"),
        "awaiting_input" => Some("human_input"),
        "paused" => Some("local_resume"),
        _ => None,
    }
}

pub(super) fn task_view(t: &Value) -> Value {
    let status = t["status"].as_str().unwrap_or("");
    let mut out = json!({
        "taskId": t["id"].as_str().unwrap_or(""),
        "workflowId": t["scope_id"].as_str().unwrap_or(""),
        "title": t["title"].as_str().unwrap_or(""),
        "kind": t["kind"].as_str().unwrap_or(""),
        "status": status,
        "terminal": is_terminal(status),
        "verified": status == "verified",
        "epoch": t["epoch"].as_i64().unwrap_or(0),
        "model": t["model"].as_str(),
        "role": t["role"].as_str(),
        "verdict": t["verdict"].as_str(),
        "updatedAt": t["updated_at"].as_i64().unwrap_or(0),
    });
    if let Some(reason) = waiting_for(status) {
        out["waitingFor"] = json!(reason);
        out["note"] = json!("任务需要本地人工介入；外部 Agent 应停止轮询并转告用户");
    }
    out
}

pub(super) fn task_result_view(t: &Value, max_bytes: usize) -> Value {
    let status = t["status"].as_str().unwrap_or("");
    let mut out = json!({
        "taskId": t["id"].as_str().unwrap_or(""),
        "workflowId": t["scope_id"].as_str().unwrap_or(""),
        "title": t["title"].as_str().unwrap_or(""),
        "status": status,
        "terminal": is_terminal(status),
        "outcome": if status == "verified" { "verified" } else { status },
        "verified": status == "verified",
        "epoch": t["epoch"].as_i64().unwrap_or(0),
        "verdict": t["verdict"],
        "claim": t["claim"],
        "evidence": t["evidence"],
        "artifacts": t["artifacts"],
        "updatedAt": t["updated_at"].as_i64().unwrap_or(0),
    });
    if let Some(reason) = waiting_for(status) {
        out["waitingFor"] = json!(reason);
    }
    if size(&out) <= max_bytes {
        return out;
    }
    out["truncated"] = json!(true);
    let artifact_count = out["artifacts"].as_array().map(Vec::len).unwrap_or(0);
    out["artifacts"] = json!({ "omitted": true, "count": artifact_count });
    if size(&out) <= max_bytes {
        return out;
    }
    out["evidence"] = json!("omitted: result exceeds size limit");
    if size(&out) <= max_bytes {
        return out;
    }
    out["claim"] = json!("omitted: result exceeds size limit");
    if size(&out) <= max_bytes {
        return out;
    }
    json!({
        "taskId": out["taskId"],
        "workflowId": out["workflowId"],
        "status": status,
        "terminal": is_terminal(status),
        "verified": status == "verified",
        "truncated": true,
        "note": "result exceeds size limit; read details from local apiarist"
    })
}

/// 结果对象组装完附加字段（note / workflowStatus 等）后的最终复验：
/// 超限时按固定顺序降级并置 `truncated=true`，保证最终对象仍落在 max_bytes 内。
pub(super) fn clamp_result(mut view: Value, max_bytes: usize) -> Value {
    if size(&view) <= max_bytes {
        return view;
    }
    view["truncated"] = json!(true);
    for field in ["artifacts", "evidence", "claim", "verdict", "title", "note"] {
        if size(&view) <= max_bytes {
            return view;
        }
        match view.get(field) {
            Some(Value::Null) | None => {}
            Some(Value::Array(rows)) if field == "artifacts" => {
                let count = rows.len();
                view["artifacts"] = json!({ "omitted": true, "count": count });
            }
            Some(_) => view[field] = json!("omitted: result exceeds size limit"),
        }
    }
    if size(&view) <= max_bytes {
        return view;
    }
    let mut minimal = Map::new();
    for key in [
        "taskId",
        "workflowId",
        "status",
        "terminal",
        "verified",
        "waitingFor",
        "workflowStatus",
        "workflowTerminal",
    ] {
        if let Some(value) = view.get(key).cloned() {
            minimal.insert(key.to_string(), value);
        }
    }
    minimal.insert("truncated".to_string(), json!(true));
    Value::Object(minimal)
}

fn size(value: &Value) -> usize {
    size_of(value)
}

pub(super) use super::inspect_events::{event_view_owned, fit_events_to_response};
pub(super) use super::inspect_output::{project_catalog, size_of};
