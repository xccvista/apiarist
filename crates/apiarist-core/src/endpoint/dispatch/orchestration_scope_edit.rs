//! dispatch 分支：编排 scope 的创建与更新（scope/create、scope/update）。

use crate::logging::LogErr;
use crate::orchestrator::task_spec::parse_task_specs;
use crate::state::{ScopeInput, TaskEventInput, TaskInput};

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_orchestration_scope_edit(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    match method {
        "orchestration/scope/update" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let scope_id = params.get("scopeId").and_then(|v| v.as_str()).unwrap_or("");
            let current = match app.store.get_scope(scope_id) {
                Ok(Some(s)) if s.project_id == pid => s,
                Ok(Some(_)) => return error_frame(id, "编排不属于当前项目"),
                Ok(None) => return error_frame(id, &format!("编排不存在: {scope_id}")),
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let max_tasks = params
                .get("maxTasks")
                .and_then(|v| v.as_i64())
                .unwrap_or(current.max_tasks);
            let concurrency = params
                .get("concurrency")
                .and_then(|v| v.as_i64())
                .unwrap_or(current.concurrency);
            let budget_ms = params
                .get("budgetMs")
                .and_then(|v| v.as_i64())
                .unwrap_or_else(|| {
                    // 未提交 budgetMs 时沿用当前值，避免只改上限却把预算冲回默认。
                    current.budget["budgetMs"].as_i64().unwrap_or(18_000)
                });
            match app
                .store
                .update_scope(&pid, scope_id, max_tasks, concurrency, budget_ms)
            {
                Ok(true) => {
                    app.store.append_task_event(TaskEventInput {
                            project_id: &pid,
                            scope_id: Some(scope_id),
                            task_id: None,
                            kind: "scope.updated",
                            category: "control",
                            message: "编排参数已更新",
                            payload: Some(&json!({ "maxTasks": max_tasks, "concurrency": concurrency, "budgetMs": budget_ms })),
                            dedupe_key: None}).ignore_with_log("任务事件补记");
                    match app.store.get_scope(scope_id) {
                        Ok(Some(sc)) => result_frame(id, json!({ "scope": sc, "projectId": pid })),
                        _ => error_frame(id, "编排读不回"),
                    }
                }
                Ok(false) => error_frame(id, "编排不存在"),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "orchestration/scope/create" => {
            let pid = match resolve_project(app, params.get("projectId").and_then(|v| v.as_str())) {
                Ok(p) => p,
                Err(e) => return error_frame(id, &e.to_string()),
            };
            let str_of = |k: &str, d: &str| {
                params
                    .get(k)
                    .and_then(|v| v.as_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| d.to_string())
            };
            let mode = str_of("mode", "fanout");
            let join = str_of("joinSemantics", "all");
            if !matches!(mode.as_str(), "fanout" | "pipeline" | "copilot" | "custom") {
                return error_frame(id, "mode 取值：fanout | pipeline | copilot | custom");
            }
            if !matches!(join.as_str(), "all" | "any" | "quorum") {
                return error_frame(id, "joinSemantics 取值：all | any | quorum");
            }
            // v27 工作区隔离：取值校验收口在 Store::create_scope，这里只透传。
            let isolation = str_of("isolation", "none");
            let max_tasks = params.get("maxTasks").and_then(|v| v.as_i64()).unwrap_or(3);
            let concurrency = params
                .get("concurrency")
                .and_then(|v| v.as_i64())
                .unwrap_or(3);
            let budget = params.get("budget").cloned().unwrap_or_else(|| json!({}));
            let specs = if params.get("tasks").is_some() {
                match parse_task_specs(params) {
                    Ok(s) => s,
                    Err(e) => return error_frame(id, &e.to_string()),
                }
            } else {
                Vec::new()
            };
            let name = str_of("name", "新编排");
            // DAG 边与检环（台账 D3）：与 orch_create 同一套纯函数，建 scope 之前校验，成环零写入。
            let (dag_titles, dag_deps): (Vec<String>, Vec<Vec<usize>>) = specs
                .iter()
                .map(|s| (s.title.clone(), s.deps.clone()))
                .unzip();
            let dag_edges =
                match crate::orchestrator::dag::build_edges(&mode, specs.len(), &dag_deps) {
                    Ok(e) => e,
                    Err(err) => return error_frame(id, &err.to_string()),
                };
            if let Err(err) =
                crate::orchestrator::dag::ensure_acyclic(&dag_titles, specs.len(), &dag_edges)
            {
                return error_frame(id, &err.to_string());
            }
            match app.store.create_scope(ScopeInput {
                project_id: &pid,
                name: &name,
                mode: &mode,
                join_semantics: &join,
                max_tasks,
                concurrency,
                budget: &budget,
                source: "manual",
                // D9：RPC / UI 创建的编排没有父会话语义（子任务 parent_session_id 也为
                // None），收件人留空 → 收敛时进收件箱 + warn，不静默丢弃。
                notify_session: None,
                isolation: &isolation,
            }) {
                Ok(sc) => {
                    let mut task_ids: Vec<String> = Vec::with_capacity(specs.len());
                    for spec in &specs {
                        // D7：human 决策节点走 create_human_task（与 orch_create 同一收口）。
                        let created = match (spec.kind, spec.ask.as_ref()) {
                            ("human", Some(ask)) => app.store.create_human_task_with_model(
                                &sc.id,
                                &spec.title,
                                spec.model.as_deref(),
                                None,
                                ask,
                            ),
                            _ => app.store.create_task(TaskInput {
                                scope_id: &sc.id,
                                title: &spec.title,
                                description: spec.description.as_deref(),
                                model: spec.model.as_deref(),
                                role: spec.role.as_deref(),
                                parent_session_id: None,
                                kind: spec.kind,
                                command: spec.command.as_deref(),
                            }),
                        };
                        match created {
                            Ok(t) => task_ids.push(t.id),
                            Err(e) => return error_frame(id, &e.to_string()),
                        }
                    }
                    // 依赖边落库（台账 D3 收口：与 orch_create 同一落库路径）。
                    if let Err(e) = app.store.add_task_deps(&sc.id, &task_ids, &dag_edges) {
                        return error_frame(id, &e.to_string());
                    }
                    app.store
                        .append_task_event(TaskEventInput {
                            project_id: &pid,
                            scope_id: Some(&sc.id),
                            task_id: None,
                            kind: "scope.created",
                            category: "control",
                            message: "创建编排",
                            payload: Some(&json!({ "mode": mode, "join": join })),
                            dedupe_key: None,
                        })
                        .ignore_with_log("任务事件补记");
                    match app.store.get_scope(&sc.id) {
                        Ok(Some(fresh)) => {
                            result_frame(id, json!({ "scope": fresh, "projectId": pid }))
                        }
                        Ok(None) => error_frame(id, "编排读不回"),
                        Err(e) => error_frame(id, &e.to_string()),
                    }
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}
