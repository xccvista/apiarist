//! dispatch 分支：编排运行状态与观测（status/event/list/export/chaos/chaos 回放/task verdict）。

use crate::logging::LogErr;
use crate::state::TaskEventInput;

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_orchestration_status(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "orchestration/task/verdict" => {
            let tid = params.get("taskId").and_then(|v| v.as_str()).unwrap_or("");
            let verdict = params.get("verdict").and_then(|v| v.as_str()).unwrap_or("");
            if !matches!(verdict, "verified" | "failed") {
                return error_frame(id, "verdict 取值：verified | failed");
            }
            let task = match app.store.get_task(tid) {
                Ok(Some(t)) => t,
                Ok(None) => return error_frame(id, &format!("任务不存在: {tid}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let actor = params
                .get("actor")
                .and_then(|v| v.as_str())
                .unwrap_or("kernel");
            let note = params.get("note").cloned().unwrap_or(Value::Null);
            // ADR 0041 D5：verified 仅限当前 verifying（单语句条件写）；failed 保留人工随时止损。
            let updated = if verdict == "verified" {
                app.store
                    .finish_task_if_status(&task.id, "verified", Some("verified"), "verifying")
            } else {
                app.store.finish_task(&task.id, "failed", Some("failed"))
            };
            match updated {
                Ok(true) => {
                    app.store
                        .append_task_event(TaskEventInput {
                            project_id: &task.project_id,
                            scope_id: Some(&task.scope_id),
                            task_id: Some(&task.id),
                            kind: "task.verdict",
                            // category 必须落在 EVENT_CATEGORIES 白名单内；actor 是自由文本，
                            // 只进 payload 留痕，不当 category 用（否则必然「非法事件分类」）。
                            category: "control",
                            message: if verdict == "verified" {
                                "裁决通过"
                            } else {
                                "裁决失败"
                            },
                            payload: Some(&json!({
                                "verdict": verdict,
                                "note": note,
                                "actor": actor,
                                "override": true,
                            })),
                            dedupe_key: Some(&format!(
                                "verdict-{}-{}-{}",
                                task.id, task.epoch, verdict
                            )),
                        })
                        .ignore_with_log("任务事件补记");
                    let mut stage = Value::Null;
                    if verdict == "verified" {
                        // 阶段推进事件：industry.stage.advance。
                        stage = crate::industry::stage_advance(&app.store, &task.project_id, actor)
                            .unwrap_or(Value::Null);
                    }
                    match app.store.get_task(&task.id) {
                        Ok(Some(t)) => result_frame(id, json!({ "task": t, "stage": stage })),
                        _ => error_frame(id, "任务读不回"),
                    }
                }
                Ok(false) if verdict == "verified" => match app.store.get_task(&task.id) {
                    Ok(Some(t))
                        if !matches!(
                            t.status.as_str(),
                            "verified" | "failed" | "cancelled" | "skipped"
                        ) =>
                    {
                        error_frame(
                            id,
                            &format!(
                                "仅核对中（verifying）的任务可裁决为 verified，当前状态：{}",
                                t.status
                            ),
                        )
                    }
                    Ok(Some(_)) => error_frame(id, "任务已终态，不能重复裁决"),
                    Ok(None) => error_frame(id, "任务不存在"),
                    Err(e) => error_frame(id, &e.to_string()),
                },
                Ok(false) => error_frame(id, "任务已终态，不能重复裁决"),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/event/list" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let limit = params.get("limit").and_then(|v| v.as_i64()).unwrap_or(200);
            let category = params
                .get("category")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            match app.store.list_task_events_filtered(&pid, limit, category) {
                Ok(events) => result_frame(id, json!({ "projectId": pid, "events": events })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/export" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let limit = params
                .get("limit")
                .and_then(|v| v.as_i64())
                .unwrap_or(5_000);
            match (
                app.store.list_scopes(&pid, true),
                app.store.list_tasks(&pid, None),
                app.store.list_task_events(&pid, limit),
            ) {
                (Ok(scopes), Ok(tasks), Ok(events)) => {
                    let mut ev = crate::audit::AuditEvent::new(None, "orch.export");
                    ev.detail = Some(json!({
                        "projectId": pid,
                        "scopes": scopes.len(),
                        "tasks": tasks.len(),
                        "events": events.len(),
                    }));
                    crate::audit::record(&app.store, ev);
                    // 统一脱敏后再出边界（敏感字段 / 命令原文）。
                    let body = crate::redact::json(&json!({
                        "scopes": scopes,
                        "tasks": tasks,
                        "events": events,
                    }));
                    result_frame(
                        id,
                        json!({
                            "projectId": pid,
                            "exportedAt": chrono::Utc::now().to_rfc3339(),
                            "scopes": body["scopes"],
                            "tasks": body["tasks"],
                            "events": body["events"],
                        }),
                    )
                }
                (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/chaos" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let kind = params.get("kind").and_then(|v| v.as_str()).unwrap_or("");
            match crate::chaos::apply(&app.store, &pid, kind) {
                Ok(n) => {
                    let now = chrono::Utc::now().timestamp_millis();
                    let mut ev = crate::audit::AuditEvent::new(None, "orch.chaos");
                    ev.detail = Some(json!({ "projectId": pid, "kind": kind, "affected": n }));
                    crate::audit::record(&app.store, ev);
                    app.store
                        .append_task_event(TaskEventInput {
                            project_id: &pid,
                            scope_id: None,
                            task_id: None,
                            kind: "scheduler.chaos",
                            category: "scheduler",
                            message: &format!("混沌注入 {kind}：影响 {n} 个任务"),
                            payload: Some(&json!({ "kind": kind, "affected": n })),
                            dedupe_key: Some(&format!("chaos-{}-{}", kind, now)),
                        })
                        .ignore_with_log("任务事件补记");
                    result_frame(id, json!({ "ok": true, "kind": kind, "affected": n }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/chaos/replay" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match crate::chaos::replay(&app.store, &pid) {
                Ok(replayed) => {
                    let now = chrono::Utc::now().timestamp_millis();
                    let detail = replayed
                        .iter()
                        .map(|(kind, n)| json!({ "kind": kind, "affected": n }))
                        .collect::<Vec<_>>();
                    let mut ev = crate::audit::AuditEvent::new(None, "orch.chaos.replay");
                    ev.detail = Some(json!({ "projectId": pid, "replayed": detail }));
                    crate::audit::record(&app.store, ev);
                    app.store
                        .append_task_event(TaskEventInput {
                            project_id: &pid,
                            scope_id: None,
                            task_id: None,
                            kind: "scheduler.chaos",
                            category: "scheduler",
                            message: &format!("混沌回放 {} 类", replayed.len()),
                            payload: Some(&json!({ "replayed": detail })),
                            dedupe_key: Some(&format!("chaos-replay-{}", now)),
                        })
                        .ignore_with_log("任务事件补记");
                    let replayed = replayed
                        .into_iter()
                        .map(|(kind, n)| json!({ "kind": kind, "affected": n }))
                        .collect::<Vec<_>>();
                    result_frame(id, json!({ "ok": true, "replayed": replayed }))
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/status" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            match (
                app.store.get_project(&pid),
                app.store.list_scopes(&pid, false),
                app.store.list_tasks(&pid, None),
                app.store.list_task_events(&pid, 50),
            ) {
                (Ok(Some(project)), Ok(scopes), Ok(tasks), Ok(events)) => {
                    let running = tasks.iter().filter(|t| t.status == "running").count();
                    let awaiting = tasks.iter().filter(|t| t.status == "awaiting").count();
                    let verified = tasks.iter().filter(|t| t.status == "verified").count();
                    let open_scopes = scopes
                        .iter()
                        .filter(|s| matches!(s.status.as_str(), "running" | "paused"))
                        .count();
                    result_frame(
                        id,
                        json!({
                            "project": project,
                            "openScopes": open_scopes,
                            "runningTasks": running,
                            "awaitingTasks": awaiting,
                            "verifiedTasks": verified,
                            "scopes": scopes,
                            "tasks": tasks,
                            "events": events,
                            // 睡眠零推理：没有待核对事件时不调用模型；
                            // modelCalls 统计进程启动以来合并窗口的模型调用次数，
                            // savedInference 同口径统计合并窗口省掉的逐事件核对调用
                            // （LLM 窗口 n-1、确定性降级 n，见 orchestrator/verification.rs）。
                            "scheduler": {
                                "state": app.orch.scheduler_state(),
                                "modelCalls": app.orch.model_calls(),
                                "savedInference": app.orch.saved_inference()
                            },
                        }),
                    )
                }
                (Err(e), _, _, _) | (_, Err(e), _, _) | (_, _, Err(e), _) | (_, _, _, Err(e)) => {
                    error_frame(id, &e.to_string())
                }
                (Ok(None), _, _, _) => error_frame(id, &format!("项目不存在: {pid}")),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
