//! dispatch 分支：编排 task 执行（claim/await/heartbeat/artifact/cancel/resume/retry/answer）。

use crate::logging::LogErr;
use crate::state::TaskEventInput;

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_orchestration_task_execution(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "orchestration/task/heartbeat" => {
            let tid = params.get("taskId").and_then(|v| v.as_str()).unwrap_or("");
            let task = match app.store.get_task(tid) {
                Ok(Some(t)) => t,
                Ok(None) => return error_frame(id, &format!("任务不存在: {tid}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let lease_ms = match app.store.get_scope(&task.scope_id) {
                Ok(Some(s)) => crate::orchestrator::budget_limits(&s).0,
                _ => 30_000,
            };
            let until = chrono::Utc::now().timestamp_millis() + lease_ms;
            match app.store.task_heartbeat(&task.id, until) {
                Ok(true) => result_frame(id, json!({ "ok": true, "leaseUntil": until })),
                Ok(false) => error_frame(id, "任务不在运行 / 等待授权 / 验证态"),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }
        "orchestration/task/await" | "orchestration/task/resume" => {
            let tid = params.get("taskId").and_then(|v| v.as_str()).unwrap_or("");
            let task = match app.store.get_task(tid) {
                Ok(Some(t)) => t,
                Ok(None) => return error_frame(id, &format!("任务不存在: {tid}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            if method == "orchestration/task/await" {
                match app.store.set_task_awaiting(&task.id) {
                    Ok(true) => {
                        app.store
                            .append_task_event(TaskEventInput {
                                project_id: &task.project_id,
                                scope_id: Some(&task.scope_id),
                                task_id: Some(&task.id),
                                kind: "task.awaiting_permission",
                                category: "control",
                                message: "等待授权：进度预算挂起为 ∞，租约继续续期",
                                payload: None,
                                dedupe_key: Some(&format!("await-{}-{}", task.id, task.epoch)),
                            })
                            .ignore_with_log("任务事件补记");
                        result_frame(id, json!({ "ok": true, "status": "awaiting" }))
                    }
                    Ok(false) => error_frame(id, "只有运行中的任务能进入等待授权"),
                    Err(e) => error_frame(id, &e.to_string()),
                }
            } else {
                let budget = app
                    .store
                    .get_scope(&task.scope_id)
                    .ok()
                    .flatten()
                    .map(|s| crate::orchestrator::budget_limits(&s).1)
                    .unwrap_or(18_000);
                match app.store.resume_task(&task.id, budget) {
                    Ok(true) => {
                        app.store
                            .append_task_event(TaskEventInput {
                                project_id: &task.project_id,
                                scope_id: Some(&task.scope_id),
                                task_id: Some(&task.id),
                                kind: "task.permission_resolved",
                                category: "control",
                                message: "授权已裁定，任务恢复运行",
                                payload: Some(&json!({ "budgetMs": budget })),
                                dedupe_key: Some(&format!("resume-{}-{}", task.id, task.epoch)),
                            })
                            .ignore_with_log("任务事件补记");
                        result_frame(id, json!({ "ok": true, "status": "running" }))
                    }
                    Ok(false) => error_frame(id, "只有等待授权的任务能恢复"),
                    Err(e) => error_frame(id, &e.to_string()),
                }
            }
        }

        "orchestration/task/claim" => {
            let tid = params.get("taskId").and_then(|v| v.as_str()).unwrap_or("");
            let claim = params.get("claim").cloned().unwrap_or(Value::Null);
            let evidence = params.get("evidence").cloned().unwrap_or_else(|| json!([]));
            match app.store.submit_claim(tid, &claim, &evidence) {
                Ok(true) => {
                    if let Ok(Some(t)) = app.store.get_task(tid) {
                        app.store.append_task_event(TaskEventInput {
                                project_id: &t.project_id,
                                scope_id: Some(&t.scope_id),
                                task_id: Some(&t.id),
                                kind: "task.verify_started",
                                category: "control",
                                message: "收到完成声明与证据，进入机械验证",
                                payload: Some(&json!({ "evidence": evidence.as_array().map(|a| a.len()).unwrap_or(0) })),
                                dedupe_key: Some(&format!("claim-{}-{}", t.id, t.epoch))}).ignore_with_log("任务事件补记");
                    }
                    result_frame(
                        id,
                        json!({ "ok": true, "status": "verifying", "note": "harness 将在下个调度 tick 裁定" }),
                    )
                }
                Ok(false) => error_frame(id, "任务不在可提交完成声明的状态"),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/task/artifact" => {
            let tid = params.get("taskId").and_then(|v| v.as_str()).unwrap_or("");
            let artifact = params.get("artifact").cloned().unwrap_or(Value::Null);
            if artifact.is_null() {
                return error_frame(id, "缺少 artifact");
            }
            match app.store.append_task_artifact(tid, &artifact) {
                Ok(Some(status)) => {
                    if let Ok(Some(t)) = app.store.get_task(tid) {
                        let terminal = is_terminal_status(&status);
                        app.store
                            .append_task_event(TaskEventInput {
                                project_id: &t.project_id,
                                scope_id: Some(&t.scope_id),
                                task_id: Some(&t.id),
                                kind: if terminal {
                                    "task.late_artifact"
                                } else {
                                    "task.artifact"
                                },
                                category: if terminal { "fence" } else { "control" },
                                message: if terminal {
                                    "终态后的迟到产物：只记录，不改状态"
                                } else {
                                    "任务产物已登记"
                                },
                                payload: Some(&artifact),
                                dedupe_key: None,
                            })
                            .ignore_with_log("任务事件补记");
                    }
                    result_frame(id, json!({ "ok": true, "status": status }))
                }
                Ok(None) => error_frame(id, &format!("任务不存在: {tid}")),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/task/cancel" => {
            let tid = params.get("taskId").and_then(|v| v.as_str()).unwrap_or("");
            match app.store.finish_task(tid, "cancelled", None) {
                Ok(true) => {
                    if let Ok(Some(t)) = app.store.get_task(tid) {
                        app.store
                            .append_task_event(TaskEventInput {
                                project_id: &t.project_id,
                                scope_id: Some(&t.scope_id),
                                task_id: Some(&t.id),
                                kind: "task.cancelled",
                                category: "terminal",
                                message: "任务被用户取消",
                                payload: None,
                                dedupe_key: Some(&format!("user-cancel-{}-{}", t.id, t.epoch)),
                            })
                            .ignore_with_log("任务事件补记");
                    }
                    result_frame(id, json!({ "ok": true, "status": "cancelled" }))
                }
                Ok(false) => error_frame(id, "任务已是终态"),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/task/retry" => {
            let tid = params.get("taskId").and_then(|v| v.as_str()).unwrap_or("");
            match app.store.retry_task(tid) {
                Ok(true) => {
                    if let Ok(Some(t)) = app.store.get_task(tid) {
                        app.store
                            .append_task_event(TaskEventInput {
                                project_id: &t.project_id,
                                scope_id: Some(&t.scope_id),
                                task_id: Some(&t.id),
                                kind: "task.epoch_advanced",
                                category: "fence",
                                message: &format!("任务重试，epoch 推进到 {}", t.epoch),
                                payload: Some(&json!({ "epoch": t.epoch })),
                                dedupe_key: Some(&format!("retry-{}-{}", t.id, t.epoch)),
                            })
                            .ignore_with_log("任务事件补记");
                        result_frame(id, json!({ "task": t }))
                    } else {
                        result_frame(id, json!({ "ok": true }))
                    }
                }
                Ok(false) => error_frame(id, "只有失败 / 取消的任务能重试"),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        // D7：human 决策节点作答。校验（B5）与分支派生（append-only 单事务、检环、
        // max_tasks 上限）全部收口在 Store::answer_human_task；这里只解析入参、
        // 补记 dag.derived 审计事件（payload 契约见 HumanAnswerOutcome::payload）。
        "orchestration/task/answer" => {
            let tid = params.get("taskId").and_then(|v| v.as_str()).unwrap_or("");
            let choices: Vec<String> = params
                .get("choices")
                .and_then(|v| v.as_array())
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str())
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let note = params
                .get("note")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string);
            match app
                .store
                .answer_human_task(tid, &choices, note.as_deref(), "answer")
            {
                Ok(out) => {
                    app.store
                        .append_task_event(TaskEventInput {
                            project_id: &out.project_id,
                            scope_id: Some(&out.scope_id),
                            task_id: Some(&out.decision_task_id),
                            kind: "dag.derived",
                            category: "control",
                            message: &format!(
                                "决策节点已作答，下游派生 {} 个后续节点",
                                out.task_ids.len()
                            ),
                            payload: Some(&out.payload()),
                            dedupe_key: Some(&format!("derived-{}-answer", out.decision_task_id)),
                        })
                        .ignore_with_log("任务事件补记");
                    result_frame(
                        id,
                        json!({ "ok": true, "status": "verified", "taskIds": out.task_ids }),
                    )
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
