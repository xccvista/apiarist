//! `orch_cancel`：取消单个子任务，或停止整个编排。

use super::{is_terminal, is_terminal_scope, record_audit, ToolEnv, ToolOutcome};
use crate::logging::LogErr;
use crate::state::TaskEventInput;
use anyhow::{Context, Result};
use serde_json::{json, Value};

/// 取消子任务（taskId）或停止整个编排（scopeId）。
pub(super) fn cancel(env: &ToolEnv<'_>, args: &Value) -> Result<ToolOutcome> {
    let task_id = args
        .get("taskId")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    let scope_id = args
        .get("scopeId")
        .and_then(|v| v.as_str())
        .map(str::to_string);
    match (task_id, scope_id) {
        (Some(tid), _) => cancel_task(env, &tid),
        (None, Some(sid)) => cancel_scope(env, &sid),
        (None, None) => {
            anyhow::bail!("参数不合契约：需要 taskId 或 scopeId 之一。");
        }
    }
}

/// 取消单个子任务：终态吸收（已终态直接返回），否则置 cancelled + 事件 + 审计。
fn cancel_task(env: &ToolEnv<'_>, task_id: &str) -> Result<ToolOutcome> {
    let task = env.store.get_task(task_id)?.context("子任务不存在。")?;
    if is_terminal(&task.status) {
        return Ok(ToolOutcome::ok(format!(
            "子任务「{}」已是终态（{}），无需取消。",
            task.title, task.status
        )));
    }
    env.store.finish_task(&task.id, "cancelled", None)?;
    // 执行中的 worker 工具循环（v26）：置位取消句柄让循环提前收尾，
    // 避免烧满 600s 预算后以 late_artifact 丢弃；无执行中循环时静默（false）。
    // C3 轮次围栏：取消同时关闭该 worker 子会话的审批投递缝。
    let hit = crate::worker::cancel_task_with_fence(&task.id, env.broker);
    env.store
        .append_task_event(TaskEventInput {
            project_id: &task.project_id,
            scope_id: Some(&task.scope_id),
            task_id: Some(&task.id),
            kind: "task.cancelled",
            category: "terminal",
            message: if hit {
                "模型取消子任务（执行中循环已通知停止）"
            } else {
                "模型取消子任务"
            },
            payload: None,
            dedupe_key: Some(&format!("tool-cancel-{}", task.id)),
        })
        .ignore_with_log("任务事件补记");
    record_audit(
        env,
        "orch.tool.cancel",
        &task.project_id,
        &json!({ "task_id": task.id }),
    );
    Ok(ToolOutcome::ok(format!("已取消子任务「{}」。", task.title)))
}

/// 停止整个编排：scope 置 stopped，非终态子任务全部取消（终态吸收不覆盖已验证任务）。
fn cancel_scope(env: &ToolEnv<'_>, scope_id: &str) -> Result<ToolOutcome> {
    let scope = env.store.get_scope(scope_id)?.context("编排不存在。")?;
    if is_terminal_scope(&scope.status) {
        return Ok(ToolOutcome::ok(format!(
            "编排「{}」已结束（{}），无需停止。",
            scope.name, scope.status
        )));
    }
    env.store.set_scope_status(&scope.id, "stopped")?;
    let tasks = env.store.list_tasks(&scope.project_id, Some(&scope.id))?;
    let mut cancelled = 0usize;
    for t in tasks.iter().filter(|t| !is_terminal(&t.status)) {
        if env
            .store
            .finish_task(&t.id, "cancelled", None)
            .unwrap_or(false)
        {
            cancelled += 1;
            // 执行中的 worker 工具循环（v26）：逐个置位取消句柄，提前收尾。
            // C3 轮次围栏：取消同时关闭各 worker 子会话的审批投递缝。
            crate::worker::cancel_task_with_fence(&t.id, env.broker);
            env.store
                .append_task_event(TaskEventInput {
                    project_id: &t.project_id,
                    scope_id: Some(&scope.id),
                    task_id: Some(&t.id),
                    kind: "task.cancelled",
                    category: "terminal",
                    message: "模型停止编排，任务取消",
                    payload: None,
                    dedupe_key: Some(&format!("tool-stop-cancel-{}", t.id)),
                })
                .ignore_with_log("任务事件补记");
        }
    }
    record_audit(
        env,
        "orch.tool.cancel",
        &scope.project_id,
        &json!({ "scope_id": scope.id, "cancelled": cancelled }),
    );
    Ok(ToolOutcome::ok(format!(
        "已停止编排「{}」，取消 {cancelled} 个未完成子任务。",
        scope.name
    )))
}
