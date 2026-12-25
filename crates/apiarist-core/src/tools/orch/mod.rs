//! 编排工具：`orch_create` / `orch_status` / `orch_cancel`（免确认，写审计 + 会话回显）。
//!
//! 这是「模型按对话创建编排」的入口：用户描述一个复杂任务，模型拆成子任务、
//! 调 `orch_create` 落一个 scope + N 个 task（`source="session"`、`parent_session_id`
//! 指向当前会话），调度器随后派发；任务终态时由 `orchestrator::notify` 把进度写回父会话。
//!
//! 与 UI / CLI 走的是同一批 `Store` 方法与同一套事件、审计口径，因此编排页看到的
//! 模型创建的编排与人手建的完全一致。
//!
//! 分工：`create` / `status` / `cancel` 各管一个工具；本文件管 schema 定义、分派与共享辅助。

mod cancel;
mod create;
mod status;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_guard;

use super::{ToolEnv, ToolOutcome};
/// `TaskSpec` / `parse_task_specs` 已搬到 `orchestrator::task_spec`，RPC 创建面与工具层共用同一套校验。
pub use crate::orchestrator::task_spec::parse_task_specs;
use anyhow::{Context, Result};
use serde_json::{json, Value};

/// 与 `orchestrator::consts::DEFAULT_BUDGET_MS` 同值；工具层不引调度器内部常量。
pub(super) const DEFAULT_BUDGET_MS: i64 = 18_000;
/// 子任务条数上限：与 `max_tasks` 的 1–5 区间一致，防止模型一口气塞过多任务。
pub(super) const MAX_TASKS: i64 = 5;

/// 三个编排工具的 JSON schema，追加进 `tools::definitions()`。
pub(super) fn definitions() -> Vec<Value> {
    vec![
        json!({
            "type": "function",
            "function": {
                "name": "orch_create",
                "description": "创建一个编排（scope）并拆出若干子任务，由调度器并行/串行执行。 \
        当用户交给你的是一个可以拆成多个独立子任务的复杂目标时使用。 \
        子任务有三种执行方式：kind=llm（默认，模型补全，可用 model 指定执行模型）、 \
        kind=command（直接执行 shell 命令/工具，如 curl 下载文件，command 给命令文本）与 \
        kind=human（待用户作答的决策节点：ask 给问题/选项/各选项的后续任务 branches， \
        作答后自动在决策节点下游派生）。 \
        创建后任务完成时会话会自动收到进度通知；也可用 orch_status 主动查询。 \
        需要当前会话已绑定项目；项目已归档时拒绝。 \
        写足迹注意：kind=command 在项目根目录执行（可直接改项目文件）； \
        kind=llm 的 worker 不直接改项目根——未启用 worktree 隔离时写交付目录，启用 worktree \
        隔离时在独立 worktree 里改、由内核提交到任务分支再由编排者合并，请按隔离方式理解其改动落点。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "description": "编排名称，简短能概括目标。" },
                        "tasks": {
                            "type": "array",
                            "description": "子任务列表，1–5 个。每项是标题字符串，或对象 {\"title\": ..., \"kind\": ..., \"command\": ..., \"model\": ..., \"role\": ..., \"ask\": ...}。",
                            "items": {
                                "oneOf": [
                                    { "type": "string" },
                                    {
                                        "type": "object",
                                        "properties": {
                                            "title": { "type": "string", "description": "子任务标题（一句话）。" },
                                            "description": { "type": "string", "description": "子任务正文：执行者能看到的全部任务定义。写清要做什么、验收标准、参考文件与约束；缺省时执行者只能看到标题，信息会严重不足。" },
                                            "kind": { "type": "string", "enum": ["llm", "command", "human"], "description": "llm=模型补全（默认）；command=直接执行 shell 命令/工具（如 curl 下载文件）；human=待用户作答的决策节点（需 ask）。" },
                                            "command": { "type": "string", "description": "命令文本，kind=command 时必填（如 curl -fsSL -o out.bin <url>）。" },
                                            "model": { "type": "string", "description": "执行该子任务的模型；缺省走角色绑定模型，再回落当前会话模型。" },
                                            "role": { "type": "string", "description": "角色绑定键（如 research / implement / review / refactor）：worker 按角色绑定表解析执行模型与角色要求；未绑定或绑定的模型不存在时自动回落。" },
                                            "ask": {
                                                "type": "object",
                                                "description": "kind=human 时必填：{\"question\": 决策问题, \"options\": [选项文案], \"branches\": {选项文案: [后续任务模板]}, 可选 \"multi\": 是否多选, \"default_choice\"+\"human_timeout_ms\": 超时按默认选项放行}。作答后所选分支物化为新子任务。",
                                                "properties": {
                                                    "question": { "type": "string", "description": "决策问题（一句话）。" },
                                                    "options": { "type": "array", "items": { "type": "string" }, "description": "选项文案列表（非空、不重复）。" },
                                                    "multi": { "type": "boolean", "description": "是否多选；缺省单选。" },
                                                    "default_choice": { "type": "string", "description": "超时放行的默认选项（须 ∈ options）。" },
                                                    "human_timeout_ms": { "type": "integer", "description": "超时毫秒数（正整数）；到点按 default_choice 放行，未配 default_choice 则一直等。" },
                                                    "branches": { "type": "object", "description": "选项文案 → 后续任务模板数组（模板同 tasks 项，kind 仅 llm/command）。" }
                                                },
                                                "required": ["question", "options", "branches"]
                                            }
                                        },
                                        "required": ["title"]
                                    }
                                ]
                            }
                        },
                        "mode": {
                            "type": "string",
                            "enum": ["fanout", "pipeline", "copilot", "custom"],
                            "description": "fanout=扇出并行，pipeline=串行流水，copilot=主副驾，custom=自定义。默认 custom。"
                        },
                        "joinSemantics": {
                            "type": "string",
                            "enum": ["all", "any", "quorum"],
                            "description": "全部完成才算完成(all)/任一完成(any)/过半完成(quorum)。默认 all。"
                        },
                        "maxTasks": { "type": "integer", "description": "子任务数上限 1–5，默认取 tasks 条数。" },
                        "concurrency": { "type": "integer", "description": "并发上限 1–5，默认 1。" },
                        "budgetMs": { "type": "integer", "description": "单任务进度预算（毫秒），5000–60000，默认 18000。" }
                    },
                    "required": ["name", "tasks"]
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "orch_status",
                "description": "查询当前项目下编排（scope）与子任务的执行进度。 \
        不带 scopeId 时列出全部编排及其进度；带 scopeId 时列出该编排下每个子任务的状态。 \
        只读，不产生任何副作用。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "scopeId": { "type": "string", "description": "可选；只查这一个编排。" }
                    }
                }
            }
        }),
        json!({
            "type": "function",
            "function": {
                "name": "orch_cancel",
                "description": "取消编排中的子任务，或停止整个编排。 \
        带 taskId 时只取消该子任务；带 scopeId 时停止整个编排（非终态子任务全部取消）。 \
        取消/停止会写审计与事件；已验证的任务不受影响（终态吸收）。 \
        仅编排者（主会话）在当前会话所属项目内可用：worker 子会话不可调用，也不能取消其它项目的编排或子任务。",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "taskId": { "type": "string", "description": "可选；要取消的子任务 id。" },
                        "scopeId": { "type": "string", "description": "可选；要停止的编排 id。" }
                    }
                }
            }
        }),
    ]
}

/// 按工具名分派到具体实现；未知工具返回 `None` 交由上层继续匹配。
/// `pub(crate)`：编排端到端测试（`orchestrator/tests/notify_tool_e2e`）要走真实工具路径。
pub(crate) fn execute(env: &ToolEnv<'_>, name: &str, args: &Value) -> Option<Result<ToolOutcome>> {
    match name {
        "orch_create" => Some(create::create(env, args)),
        "orch_status" => Some(status::status(env, args)),
        "orch_cancel" => Some(cancel::cancel(env, args)),
        _ => None,
    }
}

/// 解析当前会话归属的项目；未绑定项目或项目已归档时返回错误文案（工具失败，让模型重试/换路径）。
pub(super) fn resolve_project(env: &ToolEnv<'_>) -> Result<String> {
    let session = env.store.get_session(env.session_id)?;
    let project_id = session
        .and_then(|s| s.project_id)
        .context("当前会话未绑定项目，无法创建编排；请先在会话中绑定项目。")?;
    let project = env
        .store
        .get_project(&project_id)?
        .with_context(|| format!("项目不存在: {project_id}"))?;
    anyhow::ensure!(project.status != "archived", "项目已归档，不能创建编排。");
    Ok(project_id)
}

/// 编排工具的统一审计写入（detail 带项目与对象 id，便于追溯「谁建的、建了什么」）。
pub(super) fn record_audit(env: &ToolEnv<'_>, action: &str, project_id: &str, detail: &Value) {
    let mut ev = crate::audit::AuditEvent::new(Some(env.session_id.to_string()), action);
    let mut d = detail.as_object().cloned().unwrap_or_default();
    d.insert(
        "project_id".to_string(),
        Value::String(project_id.to_string()),
    );
    ev.detail = Some(Value::Object(d));
    crate::audit::record(env.store, ev);
}

/// 任务终态判定（与 `endpoint::session::is_terminal_status` 同口径，避免跨模块私有依赖）。
pub(super) fn is_terminal(status: &str) -> bool {
    matches!(status, "verified" | "failed" | "cancelled")
}

/// scope 是否已结束（done / failed / stopped / deleted 不再产生新执行）。
pub(super) fn is_terminal_scope(status: &str) -> bool {
    matches!(status, "done" | "failed" | "stopped" | "deleted")
}
