//! dispatch 分支：编排 scope 生命周期（delete/pause/resume/release/stop/takeover/list）与 task 创建/列表。

use crate::logging::LogErr;
use crate::orchestrator::task_spec::parse_task_specs;
use crate::state::{TaskEventInput, TaskInput};

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

/// 把单数 title/kind/command 组装成 tasks 数组形态，交给 task_spec 做同一套校验；
/// kind 缺省 llm、command/description 缺省 None。
fn single_spec(params: &Value) -> anyhow::Result<Vec<crate::orchestrator::task_spec::TaskSpec>> {
    // description（v26 起执行与核对共用的任务定义）必须能透传：派发面只给标题的话，
    // worker 与语义核对都拿不到验收口径。trim / 空串口径与 task_spec 共用 opt_str。
    let opt = |key: &str| crate::orchestrator::task_spec::opt_str(params.get(key));
    let title = params.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let kind = params.get("kind").and_then(|v| v.as_str()).unwrap_or("llm");

    let mut item = serde_json::Map::new();
    item.insert("title".to_string(), json!(title));
    item.insert("kind".to_string(), json!(kind));
    for key in ["command", "description"] {
        if let Some(value) = opt(key) {
            item.insert(key.to_string(), json!(value));
        }
    }

    let mut wrapped = serde_json::Map::new();
    wrapped.insert("tasks".to_string(), Value::Array(vec![Value::Object(item)]));
    parse_task_specs(&Value::Object(wrapped))
}

pub(super) async fn dispatch_orchestration_scope_lifecycle(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "orchestration/scope/list" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let include_deleted = params
                .get("includeDeleted")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);
            match app.store.list_scopes(&pid, include_deleted) {
                Ok(scopes) => result_frame(id, json!({ "projectId": pid, "scopes": scopes })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }
        "orchestration/scope/pause"
        | "orchestration/scope/resume"
        | "orchestration/scope/stop"
        | "orchestration/scope/delete" => {
            let scope_id = params.get("scopeId").and_then(|v| v.as_str()).unwrap_or("");
            let scope = match app.store.get_scope(scope_id) {
                Ok(Some(s)) => s,
                Ok(None) => return error_frame(id, &format!("编排不存在: {scope_id}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let (status, event_kind, message) = match method {
                "orchestration/scope/pause" => ("paused", "scope.paused", "编排已暂停"),
                "orchestration/scope/resume" => ("running", "scope.resumed", "编排已恢复"),
                "orchestration/scope/stop" => ("stopped", "scope.stopped", "编排已停止"),
                _ => ("deleted", "scope.deleted", "编排已删除（软删除）"),
            };
            match app.store.set_scope_status(&scope.id, status) {
                Ok(true) => {}
                Ok(false) => return error_frame(id, "编排已结束，状态不可再变更"),
                Err(e) => return error_frame(id, &e.to_string()),
            }
            match method {
                "orchestration/scope/pause" => {
                    app.store
                        .pause_scope_tasks(&scope.id)
                        .ignore_with_log("暂停范围任务");
                    // D7（A3）：等输入的决策节点不随暂停存活——转 cancelled，问题卡退场。
                    exit_human_questions(app, &scope);
                }
                "orchestration/scope/resume" => {
                    app.store
                        .resume_scope_tasks(&scope.id)
                        .ignore_with_log("恢复范围任务");
                }
                "orchestration/scope/stop" => {
                    // 停止：非终态任务全部取消（终态吸收保证不覆盖已验证任务）。
                    if let Ok(tasks) = app.store.list_tasks(&scope.project_id, Some(&scope.id)) {
                        for t in tasks.iter().filter(|t| !is_terminal_status(&t.status)) {
                            if app
                                .store
                                .finish_task(&t.id, "cancelled", None)
                                .unwrap_or(false)
                            {
                                app.store
                                    .append_task_event(TaskEventInput {
                                        project_id: &t.project_id,
                                        scope_id: Some(&scope.id),
                                        task_id: Some(&t.id),
                                        kind: "task.cancelled",
                                        category: "terminal",
                                        message: "编排停止，任务取消",
                                        payload: None,
                                        dedupe_key: Some(&format!("stop-cancel-{}", t.id)),
                                    })
                                    .ignore_with_log("任务事件补记");
                            }
                        }
                    }
                }
                _ => {}
            }
            app.store
                .append_task_event(TaskEventInput {
                    project_id: &scope.project_id,
                    scope_id: Some(&scope.id),
                    task_id: None,
                    kind: event_kind,
                    category: "control",
                    message,
                    payload: None,
                    dedupe_key: None,
                })
                .ignore_with_log("任务事件补记");
            result_frame(id, json!({ "ok": true, "status": status }))
        }
        "orchestration/scope/takeover" | "orchestration/scope/release" => {
            let scope_id = params.get("scopeId").and_then(|v| v.as_str()).unwrap_or("");
            let scope = match app.store.get_scope(scope_id) {
                Ok(Some(s)) => s,
                Ok(None) => return error_frame(id, &format!("编排不存在: {scope_id}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            if matches!(scope.status.as_str(), "done" | "failed" | "deleted") {
                return error_frame(id, "编排已结束，不可接管/释放");
            }
            let is_takeover = method == "orchestration/scope/takeover";
            let status = if is_takeover { "paused" } else { "running" };
            match app.store.set_scope_status(&scope.id, status) {
                Ok(true) => {}
                Ok(false) => return error_frame(id, "编排已结束，状态不可再变更"),
                Err(e) => return error_frame(id, &e.to_string()),
            }
            if is_takeover {
                app.store
                    .pause_scope_tasks(&scope.id)
                    .ignore_with_log("暂停范围任务");
                // 接管即暂停的超集：决策节点问题卡同样退场（与 scope/pause 同口径）。
                exit_human_questions(app, &scope);
            } else {
                app.store
                    .resume_scope_tasks(&scope.id)
                    .ignore_with_log("恢复范围任务");
            }
            let mut affected = 0usize;
            if let Ok(tasks) = app.store.list_tasks(&scope.project_id, Some(&scope.id)) {
                let want = if is_takeover { "paused" } else { "running" };
                affected = tasks.iter().filter(|t| t.status == want).count();
            }
            let mode = if is_takeover { "human" } else { "auto" };
            if let Err(e) = app.store.set_scope_control_mode(&scope.id, mode) {
                return error_frame(id, &e.to_string());
            }
            let event_kind = if is_takeover {
                "scope.takeover"
            } else {
                "scope.released"
            };
            let message = if is_takeover {
                "编排已接管"
            } else {
                "编排已释放"
            };
            app.store
                .append_task_event(TaskEventInput {
                    project_id: &scope.project_id,
                    scope_id: Some(&scope.id),
                    task_id: None,
                    kind: event_kind,
                    category: "control",
                    message,
                    payload: Some(&json!({ "scopeId": scope.id, "affectedTasks": affected })),
                    dedupe_key: None,
                })
                .ignore_with_log("任务事件补记");
            match app.store.get_scope(&scope.id) {
                Ok(Some(s)) => result_frame(id, json!({ "scope": s })),
                Ok(None) => error_frame(id, "编排不存在"),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/task/create" => {
            let scope_id = params.get("scopeId").and_then(|v| v.as_str()).unwrap_or("");
            let model = params.get("model").and_then(|v| v.as_str());
            // 角色绑定键（D5）：与 model 同为参数级透传，落库后由 resolve_for 消费。
            let role = params.get("role").and_then(|v| v.as_str());
            let parent = params.get("parentSessionId").and_then(|v| v.as_str());
            let specs = match single_spec(params) {
                Ok(s) => s,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let spec = match specs.first() {
                Some(s) => s,
                // single_spec 恒组装一条；取不到说明组装口径被改坏，按契约错误返回。
                None => return error_frame(id, "参数不合契约：title 缺失。"),
            };
            match app.store.create_task(TaskInput {
                scope_id,
                title: &spec.title,
                description: spec.description.as_deref(),
                model,
                role,
                parent_session_id: parent,
                kind: spec.kind,
                command: spec.command.as_deref(),
            }) {
                Ok(t) => {
                    // 回执只表示「已受理 · 非完成」，真正开始走 task.started。
                    app.store
                        .append_task_event(TaskEventInput {
                            project_id: &t.project_id,
                            scope_id: Some(&t.scope_id),
                            task_id: Some(&t.id),
                            kind: "task.dispatch.accepted",
                            category: "control",
                            message: "任务已受理（非完成）",
                            payload: Some(&json!({ "title": t.title })),
                            dedupe_key: Some(&format!("accepted-{}", t.id)),
                        })
                        .ignore_with_log("任务事件补记");
                    result_frame(id, json!({ "task": t }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/task/list" => {
            let scope_id = params.get("scopeId").and_then(|v| v.as_str());
            let (pid, sid) = match scope_id {
                Some(sid) => match app.store.get_scope(sid) {
                    Ok(Some(s)) => (s.project_id, Some(s.id)),
                    Ok(None) => return error_frame(id, &format!("编排不存在: {sid}")),
                    Err(e) => return error_frame(id, &e.to_string()),
                },
                None => {
                    match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                        Ok(p) => (p, None),
                        Err(e) => return error_frame(id, &e.to_string()),
                    }
                }
            };
            match app.store.list_tasks(&pid, sid.as_deref()) {
                Ok(tasks) => result_frame(id, json!({ "projectId": pid, "tasks": tasks })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}

/// D7（A3 / 操作 6）：暂停 / 接管收口——`awaiting_input` 决策节点转 `cancelled`
/// 并逐条补 terminal 事件（「问题卡退场」，GUI 据终态收起卡片，不再可答）。
/// 失败只告警不阻断主流程：暂停语义已生效，退场是补偿。
fn exit_human_questions(app: &Arc<App>, scope: &crate::state::ScopeRow) {
    let ids = match app.store.cancel_awaiting_input_tasks(&scope.id) {
        Ok(ids) => ids,
        Err(e) => {
            log::warn!("决策节点退场失败（scope={}）: {e}", scope.id);
            return;
        }
    };
    for id in ids {
        app.store
            .append_task_event(TaskEventInput {
                project_id: &scope.project_id,
                scope_id: Some(&scope.id),
                task_id: Some(&id),
                kind: "task.cancelled",
                category: "terminal",
                message: "编排暂停，决策节点问题卡退场（已取消）",
                payload: None,
                dedupe_key: Some(&format!("pause-cancel-{id}")),
            })
            .ignore_with_log("任务事件补记");
    }
}
