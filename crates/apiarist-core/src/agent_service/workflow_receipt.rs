//! 工作流回执与内核任务 payload 组装（纯函数）。

use super::error::ServiceError;
use super::resolve::ResolvedModel;
use super::workflow_parse::{SubmitPlan, TaskSpecInput};
use serde_json::{json, Value};

pub(super) fn missing_response() -> ServiceError {
    ServiceError::new("JOURNAL_ERROR", "幂等日志缺少响应")
}

pub(super) fn short_tag(key: &str) -> String {
    crate::state::sha256_hex(key.as_bytes())
        .chars()
        .take(16)
        .collect()
}

pub(super) fn scope_id_of(created: &Value) -> Result<String, ServiceError> {
    created["scope"]["id"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| ServiceError::kernel("内核未返回编排 id"))
}

pub(super) fn build_kernel_tasks(
    tasks: &[TaskSpecInput],
    resolved: &[Option<ResolvedModel>],
) -> Vec<Value> {
    tasks
        .iter()
        .enumerate()
        .map(|(i, task)| {
            let mut item = json!({ "title": task.title, "kind": task.kind });
            if let Some(d) = &task.description {
                item["description"] = json!(d);
            }
            if let Some(m) = resolved.get(i).and_then(|r| r.as_ref()) {
                item["model"] = json!(m.model);
            }
            if let Some(r) = &task.role {
                item["role"] = json!(r);
            }
            if let Some(c) = &task.command {
                item["command"] = json!(c);
            }
            if let Some(a) = &task.ask {
                item["ask"] = a.clone();
            }
            if !task.deps.is_empty() {
                item["deps"] = json!(task.deps);
            }
            item
        })
        .collect()
}

pub(super) fn task_receipts(tasks: &[Value]) -> Vec<Value> {
    tasks
        .iter()
        .map(|t| {
            json!({
                "taskId": t["id"].as_str().unwrap_or(""),
                "title": t["title"].as_str().unwrap_or(""),
                "kind": t["kind"].as_str().unwrap_or(""),
                "status": t["status"].as_str().unwrap_or(""),
                "model": t["model"].as_str(),
            })
        })
        .collect()
}

pub(super) fn receipt(plan: &SubmitPlan, scope_id: &str, tasks: &[Value]) -> Value {
    let mut out = json!({
        "projectId": plan.project_id,
        "workflowId": scope_id,
        "accepted": true,
        "state": "accepted",
        "recovered": false,
        "requestId": plan.request_id,
        "localOnly": plan.local_only,
        "note": "已受理，不代表完成；请用 apiarist_task_status / apiarist_task_result / apiarist_events 轮询",
        "tasks": task_receipts(tasks),
    });
    if let Some(reference) = &plan.knowledge_ref {
        out["knowledgeRef"] = json!(reference);
    }
    out
}
