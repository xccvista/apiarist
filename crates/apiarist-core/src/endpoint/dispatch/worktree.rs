//! dispatch 分支：worktree 隔离（probe / list / add / remove / merge）。
//!
//! `worktree/merge` **只登记审批**，不执行合并（对齐 `project/archive` 的
//! 「申请 → 批准 → 执行」）。执行在 `approval::apply` 里发生，见 `worktree::merge_request`。

use serde_json::{json, Value};
use std::sync::Arc;

use super::super::*;
use super::UNHANDLED;

pub(super) async fn dispatch_worktree_1(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    let project_id = params
        .get("projectId")
        .and_then(|v| v.as_str())
        .unwrap_or("");
    let worktree_path = params
        .get("worktreePath")
        .and_then(|v| v.as_str())
        .unwrap_or("");

    match method {
        "worktree/probe" => {
            if let Some(frame) = project_error_frame(app, project_id, &id) {
                return frame;
            }
            match crate::worktree::probe::probe(&app.store, project_id).await {
                Ok(outcome) => result_frame(id, json!(outcome)),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "worktree/list" => {
            if let Some(frame) = project_error_frame(app, project_id, &id) {
                return frame;
            }
            // 项目 git 不可用时列表为空是合法状态：回空数组 + 降级文案，不报错。
            match crate::worktree::probe::probe(&app.store, project_id).await {
                Ok(p) if !p.available => {
                    result_frame(id, json!({ "worktrees": [], "message": p.message }))
                }
                Ok(_) => {
                    match crate::worktree::primitives::list_worktrees(&app.store, project_id).await
                    {
                        Ok(worktrees) => result_frame(id, json!({ "worktrees": worktrees })),
                        Err(e) => error_frame(id, &e.to_string()),
                    }
                }
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "worktree/add" => {
            if let Some(frame) = project_error_frame(app, project_id, &id) {
                return frame;
            }
            let task_id = params
                .get("taskId")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty());
            match crate::worktree::primitives::add_worktree(&app.store, project_id, task_id).await {
                Ok(report) => result_frame(id, json!(report)),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "worktree/remove" => {
            if let Some(frame) = project_error_frame(app, project_id, &id) {
                return frame;
            }
            if worktree_path.is_empty() {
                return error_frame(id, "移除 worktree 需要 worktreePath");
            }
            match crate::worktree::primitives::remove_worktree(
                &app.store,
                project_id,
                worktree_path,
            )
            .await
            {
                Ok(report) => result_frame(
                    id,
                    json!({ "ok": true, "branchKept": report.branch_kept, "message": report.message }),
                ),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        "worktree/merge" => {
            if let Some(frame) = project_error_frame(app, project_id, &id) {
                return frame;
            }
            if worktree_path.is_empty() {
                return error_frame(id, "申请合并需要 worktreePath");
            }
            // 只登记，不合并；批准后由 approval::apply 执行。
            match crate::worktree::merge_request::request_merge(
                &app.store,
                project_id,
                worktree_path,
            )
            .await
            {
                Ok(item) => result_frame(id, json!({ "ok": true, "pending": true, "item": item })),
                Err(e) => error_frame(id, &e.to_string()),
            }
        }

        _ => UNHANDLED.to_string(),
    }
}

/// 项目必须存在；不存在时回中文错误帧（与既有域口径一致）。
/// `Some(frame)` 表示已经可以立即返回的错误帧。
fn project_error_frame(app: &Arc<App>, project_id: &str, id: &Value) -> Option<String> {
    if project_id.is_empty() {
        return Some(error_frame(id.clone(), "缺少 projectId"));
    }
    match app.store.get_project(project_id) {
        Ok(Some(_)) => None,
        Ok(None) => Some(error_frame(
            id.clone(),
            &format!("项目不存在: {project_id}"),
        )),
        Err(e) => Some(error_frame(id.clone(), &e.to_string())),
    }
}
