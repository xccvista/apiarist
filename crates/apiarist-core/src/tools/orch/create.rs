//! `orch_create`：建 scope + N 个 task，落事件、审计与会话回显。

use super::{parse_task_specs, resolve_project, DEFAULT_BUDGET_MS, MAX_TASKS};
use super::{ToolEnv, ToolOutcome};
use crate::logging::LogErr;
use crate::orchestrator::dag;
use crate::state::{MessageInput, ScopeInput, TaskEventInput, TaskInput};
use anyhow::Result;
use serde_json::json;

/// 创建编排：校验参数 → 建 scope → 建子任务（父会话 = 当前会话）→ 事件 / 审计 / 回显。
pub(super) fn create(env: &ToolEnv<'_>, args: &serde_json::Value) -> Result<ToolOutcome> {
    let project_id = resolve_project(env)?;
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .trim()
        .to_string();
    anyhow::ensure!(!name.is_empty(), "参数不合契约：缺少 name（编排名称）。");

    let mode = args
        .get("mode")
        .and_then(|v| v.as_str())
        .unwrap_or("custom");
    anyhow::ensure!(
        matches!(mode, "fanout" | "pipeline" | "copilot" | "custom"),
        "mode 仅支持 fanout / pipeline / copilot / custom。"
    );
    let join = args
        .get("joinSemantics")
        .and_then(|v| v.as_str())
        .unwrap_or("all");
    anyhow::ensure!(
        matches!(join, "all" | "any" | "quorum"),
        "joinSemantics 仅支持 all / any / quorum。"
    );

    let specs = parse_task_specs(args)?;
    anyhow::ensure!(
        !specs.is_empty(),
        "参数不合契约：tasks 至少需要一个非空标题。"
    );
    anyhow::ensure!(
        (specs.len() as i64) <= MAX_TASKS,
        "tasks 上限 {MAX_TASKS} 个，当前 {} 个。",
        specs.len()
    );

    let max_tasks = args
        .get("maxTasks")
        .and_then(|v| v.as_i64())
        .unwrap_or(specs.len() as i64);
    anyhow::ensure!(
        (1..=MAX_TASKS).contains(&max_tasks),
        "maxTasks 取值 1–{MAX_TASKS}。"
    );
    let concurrency = args
        .get("concurrency")
        .and_then(|v| v.as_i64())
        .unwrap_or(1);
    anyhow::ensure!(
        (1..=MAX_TASKS).contains(&concurrency),
        "concurrency 取值 1–{MAX_TASKS}。"
    );
    let budget_ms = args
        .get("budgetMs")
        .and_then(|v| v.as_i64())
        .unwrap_or(DEFAULT_BUDGET_MS);
    anyhow::ensure!(
        (5_000..=60_000).contains(&budget_ms),
        "budgetMs 取值 5000–60000。"
    );

    // DAG 边与检环（台账 D3）：mode 生边 + 成环即拒，放在建 scope **之前**，成环零写入。
    let dag_titles: Vec<String> = specs.iter().map(|s| s.title.clone()).collect();
    let dag_deps: Vec<Vec<usize>> = specs.iter().map(|s| s.deps.clone()).collect();
    let dag_edges = dag::build_edges(mode, specs.len(), &dag_deps)?;
    dag::ensure_acyclic(&dag_titles, specs.len(), &dag_edges)?;

    let budget = json!({ "budgetMs": budget_ms });
    let scope = env.store.create_scope(ScopeInput {
        isolation: "none",
        project_id: &project_id,
        name: &name,
        mode,
        join_semantics: join,
        max_tasks,
        concurrency,
        budget: &budget,
        source: "session",
        // D9：会话创建的编排，收敛唤醒收件人 = 建编排的父会话（建时固化，触发时不回查）。
        notify_session: Some(env.session_id),
    })?;

    // 默认模型 = 创建编排的会话所用模型；子任务自带的 model 优先。
    // 两者都没有时留 None，由 worker 退回默认端点（resolve_for）。
    let session_model = env
        .store
        .get_session(env.session_id)?
        .and_then(|s| s.model)
        .filter(|m| !m.trim().is_empty());

    let mut task_ids: Vec<String> = Vec::with_capacity(specs.len());
    let command_count = specs.iter().filter(|s| s.kind == "command").count();
    let human_count = specs.iter().filter(|s| s.kind == "human").count();
    for spec in &specs {
        // D7：human 决策节点走 create_human_task（ask 创建期定稿、内核校验，台账 B4）；
        // parse_task_specs 已保证 human 必带 ask，None 分支只是类型收窄兜底。
        let task = match (spec.kind, spec.ask.as_ref()) {
            ("human", Some(ask)) => {
                env.store
                    .create_human_task(&scope.id, &spec.title, Some(env.session_id), ask)?
            }
            _ => {
                let model = spec.model.clone().or_else(|| session_model.clone());
                env.store.create_task(TaskInput {
                    scope_id: &scope.id,
                    title: &spec.title,
                    description: spec.description.as_deref(),
                    model: model.as_deref(),
                    role: spec.role.as_deref(),
                    parent_session_id: Some(env.session_id),
                    kind: spec.kind,
                    command: spec.command.as_deref(),
                })?
            }
        };
        task_ids.push(task.id);
    }

    // 依赖边落库（下标 → task id 翻译在 Store 内完成）。
    env.store.add_task_deps(&scope.id, &task_ids, &dag_edges)?;

    env.store
        .append_task_event(TaskEventInput {
            project_id: &project_id,
            scope_id: Some(&scope.id),
            task_id: None,
            kind: "scope.created",
            category: "control",
            message: "模型创建编排",
            payload: Some(&json!({
                "mode": mode,
                "join": join,
                "source": "session",
                "task_count": specs.len(),
                "command_tasks": command_count,
                "human_tasks": human_count,
            })),
            dedupe_key: None,
        })
        .ignore_with_log("任务事件补记");

    let mut ev =
        crate::audit::AuditEvent::new(Some(env.session_id.to_string()), "orch.tool.create");
    ev.detail = Some(json!({
        "project_id": project_id,
        "scope_id": scope.id,
        "mode": mode,
        "join": join,
        "task_ids": task_ids,
        "task_count": specs.len(),
        "command_tasks": command_count,
        "human_tasks": human_count,
    }));
    crate::audit::record(env.store, ev);

    // 审计回显：会话里留一条系统卡，用户立即可见「模型建了什么」。
    let cmd_note = if command_count > 0 {
        format!(" · 其中 {command_count} 个执行命令")
    } else {
        String::new()
    };
    let human_note = if human_count > 0 {
        format!(" · 其中 {human_count} 个待用户决策")
    } else {
        String::new()
    };
    let echo = format!(
        "已创建编排「{name}」（{mode} · {} 个子任务{cmd_note}{human_note} · 并发 {concurrency}）。任务完成后会自动在这里通知进度。",
        specs.len()
    );
    env.store
        .add_message_typed(MessageInput {
            session_id: env.session_id,
            role: "assistant",
            content: &echo,
            usage: None,
            reasoning: None,
            tool_json: None,
            kind: "system",
            dedup_key: Some(&format!("orch-echo-{}", scope.id)),
        })
        .ignore_with_log("编排创建回显写入");

    Ok(ToolOutcome::ok(format!(
        "已创建编排「{name}」（scope={}），含 {} 个子任务：{}。 \
调度器正在派发执行，完成时本会话会收到进度通知；也可用 orch_status 主动查询。",
        scope.id,
        specs.len(),
        task_ids.join("、")
    )))
}
