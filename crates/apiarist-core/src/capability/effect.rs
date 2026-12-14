//! capability：effect。

use crate::logging::LogErr;

use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

use crate::state::{ScopeInput, Store, TaskEventInput, TaskInput};

use super::*;

/// 一次命令效果执行结果：只记录内核动作与追加约束，不执行插件代码。
#[derive(Debug, Clone, Serialize)]
pub struct EffectOutcome {
    /// 实际执行的影响类型（`none` / `write-intent` / `workflow-action`）。
    pub effect: String,
    /// 内核动作摘要（写意图 id、编排 id 等），用于回显与审计对账。
    pub detail: Value,
    /// 追加到本轮 system 指令后的约束说明；`none` 时为 None。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub instruction: Option<String>,
}

/// 执行命令声明的 `effect`：只调用内核既有能力，不授予新的写句柄。
///
/// - `write-intent`：按 `write.path` 在会话工作目录内登记写意图；冲突时拒绝并占用
///   FIFO 队列位（与 `claim_write_intent` 语义一致）；成功写审计；
/// - `workflow-action`：在会话所属项目创建编排 Scope 与首个 Task；无项目 / 项目归档时拒绝；
/// - `none`：不产生副作用。
pub fn apply_effect(
    store: &Store,
    session_id: &str,
    project_id: Option<&str>,
    working_dir: Option<&Path>,
    resolved: &ResolvedCommand,
) -> Result<EffectOutcome> {
    let c = &resolved.contribution;
    match c.effect.as_str() {
        "write-intent" => {
            let decl = c
                .write
                .as_ref()
                .context("write-intent 声明缺少 write 数据")?;
            let root = working_dir.context("会话尚未分配工作目录，无法执行写意图声明")?;
            let target = root.join(decl.path.trim());
            anyhow::ensure!(
                target.starts_with(root),
                "write.path 越出会话工作目录：{}",
                decl.path
            );
            let target_str = target.to_string_lossy().to_string();
            match store.claim_write_intent(session_id, &target_str, None, None)? {
                crate::state::WriteIntentClaim::Granted(row) => {
                    let mut ev = crate::audit::AuditEvent::new(
                        Some(session_id.to_string()),
                        "capability.effect.write_intent",
                    );
                    ev.path = Some(target_str.clone());
                    ev.detail = Some(serde_json::json!({
                        "kind": c.kind,
                        "id": c.capability_id,
                        "slug": c.slug,
                        "project_id": project_id,
                        "write_intent_id": row.id,
                        "purpose": decl.purpose,
                    }));
                    crate::audit::record(store, ev);
                    Ok(EffectOutcome {
                        effect: "write-intent".into(),
                        detail: serde_json::json!({
                            "path": target_str,
                            "writeIntentId": row.id,
                        }),
                        instruction: Some(format!(
                            "本次执行的写意图已登记（id={}），目标路径：{}。\
                             只能在该路径内写入；冲突仲裁、租约与审计由内核负责。",
                            row.id, target_str
                        )),
                    })
                }
                crate::state::WriteIntentClaim::Conflict {
                    holder_session,
                    lease_until,
                    queue_position,
                    ..
                } => {
                    let held = lease_until
                        .map(|t| format!("（lease 至 {t}）"))
                        .unwrap_or_default();
                    anyhow::bail!(
                        "写意图冲突：{} 正被会话 {holder_session} 持有{held}；\
                         本次已排队（第 {queue_position} 位），释放后重试即可按 FIFO 获准",
                        decl.path
                    );
                }
            }
        }
        "workflow-action" => {
            let decl = c
                .workflow
                .as_ref()
                .context("workflow-action 声明缺少 workflow 数据")?;
            let pid = project_id.context("工作流动作必须归属项目；当前会话未绑定项目")?;
            let project = store
                .get_project(pid)?
                .with_context(|| format!("项目不存在：{pid}"))?;
            anyhow::ensure!(project.status != "archived", "项目已归档，不能创建编排");
            let concurrency = decl.max_tasks.clamp(1, 5);
            let scope = store.create_scope(ScopeInput {
                isolation: "none",
                project_id: pid,
                name: &decl.title,
                mode: &decl.mode,
                join_semantics: "all",
                max_tasks: decl.max_tasks,
                concurrency,
                budget: &serde_json::json!({}),
                source: "session",
                // D9：能力命令在会话里建编排，唤醒收件人 = 当前会话（与子任务父会话一致）。
                notify_session: Some(session_id),
            })?;
            let task = store.create_task(TaskInput {
                scope_id: &scope.id,
                title: &decl.title,
                description: None,
                model: None,
                role: None,
                parent_session_id: Some(session_id),
                kind: "llm",
                command: None,
            })?;
            store
                .append_task_event(TaskEventInput {
                    project_id: pid,
                    scope_id: Some(&scope.id),
                    task_id: Some(&task.id),
                    kind: "scope.created",
                    category: "control",
                    message: "能力命令创建编排",
                    payload: Some(&serde_json::json!({
                        "kind": c.kind,
                        "id": c.capability_id,
                        "slug": c.slug,
                        "mode": decl.mode,
                    })),
                    dedupe_key: None,
                })
                .ignore_with_log("任务事件补记");
            let mut ev = crate::audit::AuditEvent::new(
                Some(session_id.to_string()),
                "capability.effect.workflow_action",
            );
            ev.detail = Some(serde_json::json!({
                "kind": c.kind,
                "id": c.capability_id,
                "slug": c.slug,
                "project_id": pid,
                "scope_id": scope.id,
                "task_id": task.id,
                "mode": decl.mode,
            }));
            crate::audit::record(store, ev);
            Ok(EffectOutcome {
                effect: "workflow-action".into(),
                detail: serde_json::json!({
                    "projectId": pid,
                    "scopeId": scope.id,
                    "taskId": task.id,
                    "mode": decl.mode,
                }),
                instruction: Some(format!(
                    "已在项目 {} 创建编排 scope={} 与首个任务 task={}（mode={}）。\
                     后续执行走既有编排接口与授权边界，不得绕过权限层。",
                    pid, scope.id, task.id, decl.mode
                )),
            })
        }
        _ => Ok(EffectOutcome {
            effect: "none".into(),
            detail: serde_json::json!({}),
            instruction: None,
        }),
    }
}
