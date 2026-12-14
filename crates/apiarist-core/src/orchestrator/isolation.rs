//! 编排任务的 worktree 隔离（ADR 0019 §3 遗留项：编排器按 scope 自动隔离）。
//!
//! `scope.isolation == "worktree"` 时，每个子任务执行前开一个内核生成的 git worktree
//! （`<data_dir>/worktrees/<projectId>/wt-<n>`，分支 `apiarist/wt-<n>`）并绑成 worker 的工作
//! 目录；执行收尾时把改动提交回该分支。一任务一分支一工作区，任务之间物理不重叠——
//! 这正是 ADR 0004 D2 后半句「保证与其他 agent 并行时不冲突」的兑现方式。
//!
//! 两条不变量：
//!
//! - **建不出工作区就按执行失败处理**，不静默回落到交付目录。回落会让「根本没改到
//!   代码」看起来像成功，用户以为改动进了仓库；显式失败才能把 git 不可用这件事暴露出来。
//! - **只提交、不合并**：合并回主线仍是人工批准事件（ADR 0019 D6），本模块不碰主线工作区。

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::state::{ScopeRow, Store, TaskRow};
use crate::worktree::{add_worktree, commit_worktree, ISOLATION_WORKTREE};

/// 本 scope 是否开启 worktree 隔离。
pub(super) fn enabled(scope: &ScopeRow) -> bool {
    scope.isolation == ISOLATION_WORKTREE
}

/// 执行前准备：为本任务建专属 worktree，返回路径。未开隔离返回 `None`。
///
/// # Errors
///
/// 项目没配根目录、根目录不是 git 仓库、仓库零提交、git 不可用——一律如实上抛，
/// 由派发侧按执行失败处理（见模块文档「两条不变量」）。
pub(super) async fn prepare(
    store: &Store,
    scope: &ScopeRow,
    task: &TaskRow,
) -> Result<Option<PathBuf>> {
    if !enabled(scope) {
        return Ok(None);
    }
    let report = add_worktree(store, &task.project_id, Some(&task.id)).await?;
    Ok(Some(PathBuf::from(report.worktree.path)))
}

/// 执行后收尾：把工作区里的改动提交回任务分支。
///
/// 失败**只记日志、不改任务结论**：提交失败时工作区原样保留，人工仍能处置；
/// 把任务判失败反而会掩盖 worker 已经产出的成果，也让「代码没丢」这件事变得不可信。
pub(super) async fn finalize(store: &Store, task: &TaskRow, dir: &Path) {
    let message = format!("orch: {}", task.title.trim());
    match commit_worktree(store, &task.project_id, dir, &task.id, &message).await {
        Ok(Some(commit)) => {
            eprintln!("任务 {} 的改动已提交回工作区分支：{commit}", task.id);
        }
        Ok(None) => {}
        Err(e) => eprintln!(
            "任务 {} 的工作区提交失败（改动原样保留，可人工处置）：{e}",
            task.id
        ),
    }
}
