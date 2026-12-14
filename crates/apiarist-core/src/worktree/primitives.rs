//! worktree：四个原语（ADR 0019 D3 / D9、spec §3）。
//!
//! 名字全部由内核生成（[`super::naming`]），调用方不能指定路径与分支名——这把
//! 越权面收敛到「编号撞车」一种，撞车由重算分支表 + 重试一次兜住。
//!
//! 每次原语执行都落审计（spec §8）：git 是**存在性真相源**，审计是**历史真相源**，
//! 两者都不落进状态库的新表（ADR 0019 D7）。

use std::path::{Path, PathBuf};

use anyhow::Result;
use serde_json::{json, Value};

use super::git_exec::{dirty_count_of, head_of, require_root, run_git, GIT_TIMEOUT, T_MERGE};
use super::probe_parse::parse_worktree_list;
use super::types::{AddReport, MergeReport, RemoveReport, WorktreeEntry};
use super::{create, naming, probe};
use crate::audit::{self, AuditEvent};
use crate::state::Store;
use crate::tools::canonical;

/// 列出某个项目下 apiarist 管理的 worktree。
///
/// git 不可用时**如实报错**（不返回空表）：`worktree/list` 的 RPC 层把错误转成
/// 「空数组 + 一条 message」，降级文案只在呈现层发生，原语层不吞故障。
pub async fn list_worktrees(store: &Store, project_id: &str) -> Result<Vec<WorktreeEntry>> {
    let root = require_root(store, project_id)?;
    let out = run_git(
        Some(&root),
        &["worktree", "list", "--porcelain"],
        GIT_TIMEOUT,
    )
    .await?
    .expect_ok("列出 worktree")?;
    let mut entries = parse_worktree_list(&out.stdout);
    // porcelain 不含 dirty，逐个工作区补跑一次 status（数量级是个位数，可接受）。
    for entry in &mut entries {
        entry.dirty = dirty_count_of(Path::new(&entry.path)).await.unwrap_or(0) > 0;
    }
    Ok(entries)
}

/// 新建一个 worktree（基线 = 项目当前 HEAD）。
///
/// 脏基线**不拒绝**（ADR 0019 D5）：拒绝会让功能对「常年脏」的用户直接不可用，
/// 而安全性有兜底——`git merge` 自身会拒绝覆盖主工作区的未提交改动。代价是任务
/// 看不到基线里的未提交改动，因此回执必须带 `warnings`，审计必须记 `dirtyBase`。
pub async fn add_worktree(
    store: &Store,
    project_id: &str,
    task_id: Option<&str>,
) -> Result<AddReport> {
    let root = require_root(store, project_id)?;
    let head = head_of(&root).await?;
    if head.is_empty() {
        anyhow::bail!("仓库还没有任何提交，无法建立 worktree 基线");
    }
    let mut branches = create::apiarist_branches(&root).await?;
    let mut index = naming::next_index(&branches);
    let mut out = create::create_once(&root, project_id, index, &head).await?;
    if !out.ok() {
        // 并发派发下同波另一个任务可能刚抢走编号：按最新分支表重算一次，仍失败如实报错。
        branches = create::apiarist_branches(&root).await?;
        index = naming::next_index(&branches);
        out = create::create_once(&root, project_id, index, &head).await?;
    }
    out.expect_ok("新建 worktree")?;

    let dirty_count = dirty_count_of(&root).await.unwrap_or(0);
    let warnings = if dirty_count > 0 {
        vec![format!(
            "基线含 {dirty_count} 处未提交改动，任务看不到这些改动；\
             合并时若与未提交改动重叠，git 会拒绝"
        )]
    } else {
        Vec::new()
    };
    let entry = WorktreeEntry {
        path: naming::worktree_path(project_id, index)
            .display()
            .to_string(),
        branch: naming::branch_name(index),
        head,
        dirty: false,
    };
    record_audit(
        store,
        "worktree.add",
        json!({
            "projectId": project_id,
            "taskId": task_id,
            "path": entry.path,
            "branch": entry.branch,
            "baseRef": entry.head,
            "dirtyBase": dirty_count > 0,
            "dirtyCount": dirty_count,
        }),
    );
    probe::invalidate(project_id);
    Ok(AddReport {
        worktree: entry,
        warnings,
    })
}

/// 移除一个 worktree，**分支一律保留**（未合并的分支是唯一副本，`-D` 就是丢工作）。
///
/// 两条拒绝：路径不是内核建的（越权面，见 [`naming::is_kernel_worktree`]）；
/// 工作区有未提交改动（删了就找不回来）。
pub async fn remove_worktree(
    store: &Store,
    project_id: &str,
    target: &str,
) -> Result<RemoveReport> {
    let root = require_root(store, project_id)?;
    let path = PathBuf::from(target);
    anyhow::ensure!(
        naming::is_kernel_worktree(project_id, &path),
        "只能移除内核创建的 worktree"
    );
    if !path.is_dir() {
        anyhow::bail!("worktree 不存在：{}", path.display());
    }
    if dirty_count_of(&path).await? > 0 {
        anyhow::bail!("该 worktree 有未提交改动，请先处置后再移除");
    }
    let branch = list_worktrees(store, project_id)
        .await?
        .into_iter()
        .find(|e| same_path(&e.path, &path))
        .map(|e| e.branch);
    let path_str = path.to_string_lossy().to_string();
    run_git(Some(&root), &["worktree", "remove", &path_str], GIT_TIMEOUT)
        .await?
        .expect_ok("移除 worktree")?;
    let message = match branch.as_deref() {
        Some(b) => format!("工作区已移除；分支 {b} 已保留（未合并的分支不删除）"),
        None => "工作区已移除；未找到对应分支".to_string(),
    };
    record_audit(
        store,
        "worktree.remove",
        json!({
            "projectId": project_id,
            "path": path_str,
            "branch": branch,
            "branchKept": branch.is_some(),
        }),
    );
    probe::invalidate(project_id);
    Ok(RemoveReport {
        path: path_str,
        branch_kept: branch.is_some(),
        message,
    })
}

/// 执行合并：`git merge --no-ff <branch>`，cwd = 主线根。
///
/// **只在人工批准之后由审批执行层调用**，不对模型暴露（ADR 0019 D6）。
/// 冲突**不抛错**：按审批执行层的既有口径回 `{ok:false, error:...}`，工作区与分支
/// 原样保留供人工处置——抛错反而会让调用方以为流程坏了。
pub async fn merge_worktree(
    store: &Store,
    project_id: &str,
    target: &str,
    author: &str,
) -> Result<MergeReport> {
    let root = require_root(store, project_id)?;
    let path = PathBuf::from(target);
    anyhow::ensure!(
        naming::is_kernel_worktree(project_id, &path),
        "只能合并内核创建的 worktree"
    );
    let entry = list_worktrees(store, project_id)
        .await?
        .into_iter()
        .find(|e| same_path(&e.path, &path))
        .ok_or_else(|| anyhow::anyhow!("worktree 不在受管列表中：{}", path.display()))?;
    let message = format!("merge: {}", entry.branch);
    let out = run_git(
        Some(&root),
        &["merge", "--no-ff", &entry.branch, "-m", &message],
        T_MERGE,
    )
    .await?;
    if !out.ok() {
        let conflicts = conflicted_files(&root).await.unwrap_or_default();
        let error = if conflicts.is_empty() {
            out.stderr
        } else {
            format!("合并冲突：{}", conflicts.join(", "))
        };
        record_audit(
            store,
            "worktree.merge.conflict",
            json!({
                "projectId": project_id,
                "worktreePath": target,
                "branch": entry.branch,
                "conflictedFiles": conflicts,
                "author": author,
            }),
        );
        probe::invalidate(project_id);
        return Ok(MergeReport {
            ok: false,
            merge_commit: None,
            conflicted_files: conflicts,
            error: Some(error),
        });
    }
    let merge_commit = head_of(&root).await.unwrap_or_default();
    record_audit(
        store,
        "worktree.merge.approved",
        json!({
            "projectId": project_id,
            "worktreePath": target,
            "branch": entry.branch,
            "mergeCommit": merge_commit,
            "author": author,
        }),
    );
    probe::invalidate(project_id);
    Ok(MergeReport {
        ok: true,
        merge_commit: Some(merge_commit),
        conflicted_files: Vec::new(),
        error: None,
    })
}

/// 冲突文件清单（`git diff --diff-filter=U` 的未合并路径）。
async fn conflicted_files(root: &Path) -> Result<Vec<String>> {
    let out = run_git(
        Some(root),
        &["diff", "--name-only", "--diff-filter=U"],
        GIT_TIMEOUT,
    )
    .await?;
    Ok(out
        .stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect())
}

/// 两个路径是否指向同一处（都按授权判定口径 canonical 后比较）。
fn same_path(a: &str, b: &Path) -> bool {
    canonical(Path::new(a)) == canonical(b)
}

/// 落一条审计。worktree 操作没有会话上下文，`session_id` 恒为 `None`。
pub(super) fn record_audit(store: &Store, action: &str, detail: Value) {
    let mut ev = AuditEvent::new(None, action);
    ev.detail = Some(detail);
    audit::record(store, ev);
}
