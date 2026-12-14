//! 审批：批准后的执行。

use crate::assets;

use crate::audit::{self, AuditEvent};

use crate::schedule;

use crate::state::{InboxItemRow, Store};

use anyhow::{bail, Result};

use serde_json::{json, Value};

use super::*;

/// 执行批准后的副作用。调用方应已通过 [`precheck`] 并完成状态迁移。
///
/// 返回结构化结果（含 `action` / `ok`），执行期失败以 `ok=false` 回显，
/// 便于批量裁定逐项展示而不中断整批。
pub async fn apply(store: &Store, item: &InboxItemRow) -> Result<Value> {
    // 二次校验：防止直接调用绕过前置条件，也防止同一申请被重复执行。
    precheck(store, item)?;
    let (action, target) = require_target(item)?;
    match action {
        "asset.delete" => match assets::apply_approval(store, item) {
            Some(Ok(asset)) => Ok(json!({
                "action": "asset.delete",
                "ok": true,
                "asset": asset,
            })),
            Some(Err(e)) => Ok(json!({
                "action": "asset.delete",
                "ok": false,
                "error": e.to_string(),
            })),
            None => bail!("资产批准流未返回结果"),
        },
        "project.archive" => {
            let outcome = store.archive_project(target);
            match outcome {
                Ok(()) => {
                    let mut ev = AuditEvent::new(None, "project.archive.approved");
                    ev.detail = Some(json!({
                        "project_id": target,
                        "inbox_item_id": item.id,
                        "decided_by": item.decided_by,
                    }));
                    audit::record(store, ev);
                    Ok(json!({
                        "action": "project.archive",
                        "ok": true,
                        "projectId": target,
                    }))
                }
                Err(e) => Ok(json!({
                    "action": "project.archive",
                    "ok": false,
                    "projectId": target,
                    "error": e.to_string(),
                })),
            }
        }
        "schedule.delete" => {
            let author = item.decided_by.as_deref().unwrap_or("user");
            match schedule::delete(store, target, author) {
                Ok(true) => Ok(json!({
                    "action": "schedule.delete",
                    "ok": true,
                    "scheduleId": target,
                })),
                Ok(false) => Ok(json!({
                    "action": "schedule.delete",
                    "ok": false,
                    "scheduleId": target,
                    "error": "定时不存在或已删除",
                })),
                Err(e) => Ok(json!({
                    "action": "schedule.delete",
                    "ok": false,
                    "scheduleId": target,
                    "error": e.to_string(),
                })),
            }
        }
        "schedule.disable" => {
            let author = item.decided_by.as_deref().unwrap_or("user");
            match schedule::toggle(store, target, false, author) {
                Ok(_) => Ok(json!({
                    "action": "schedule.disable",
                    "ok": true,
                    "scheduleId": target,
                })),
                Err(e) => Ok(json!({
                    "action": "schedule.disable",
                    "ok": false,
                    "scheduleId": target,
                    "error": e.to_string(),
                })),
            }
        }
        "industry.checker.approve" => {
            let pack_id = item
                .payload
                .get("packId")
                .and_then(Value::as_str)
                .unwrap_or("");
            let tool_id = item
                .payload
                .get("toolId")
                .and_then(Value::as_str)
                .unwrap_or("");
            let author = item.decided_by.as_deref().unwrap_or("user");
            match crate::industry::approve_toolgen(store, pack_id, tool_id, author) {
                Ok(draft) => Ok(json!({
                    "action": "industry.checker.approve",
                    "ok": true,
                    "packId": pack_id,
                    "toolId": tool_id,
                    "draftRev": draft.rev,
                })),
                Err(e) => Ok(json!({
                    "action": "industry.checker.approve",
                    "ok": false,
                    "packId": pack_id,
                    "toolId": tool_id,
                    "error": e.to_string(),
                })),
            }
        }
        "worktree.merge" => {
            let author = item.decided_by.as_deref().unwrap_or("user");
            match crate::worktree::merge_request::execute_merge(
                store,
                &item.project_id,
                target,
                author,
            )
            .await
            {
                Ok(report) if report.ok => Ok(json!({
                    "action": "worktree.merge",
                    "ok": true,
                    "worktreePath": target,
                    "mergeCommit": report.merge_commit,
                })),
                Ok(report) => Ok(json!({
                    "action": "worktree.merge",
                    "ok": false,
                    "worktreePath": target,
                    "conflictedFiles": report.conflicted_files,
                    "error": report.error,
                })),
                Err(e) => Ok(json!({
                    "action": "worktree.merge",
                    "ok": false,
                    "worktreePath": target,
                    "error": e.to_string(),
                })),
            }
        }
        _ => bail!("不支持的收件箱动作：{action}"),
    }
}
