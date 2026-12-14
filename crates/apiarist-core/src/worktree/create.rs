//! worktree：新建流程（分支编号读数 + 一次 `worktree add`）。
//!
//! 从 `primitives.rs` 拆出，保持单文件 < 300 行；职责只有「`add` 需要的两段」。

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::git_exec::{run_git, GitOut, GIT_TIMEOUT};
use super::naming;

/// 现有 apiarist worktree 分支名（`refs/heads/apiarist/wt-*`）。
///
/// 模式**必须带 glob 星号**：`for-each-ref` 对不含星号的字面量只按「完全相等或到
/// 斜杠为止的前缀」匹配，`refs/heads/apiarist/wt-` 匹配不到 `refs/heads/apiarist/wt-1`
/// （git 2.53.0 实测）。编号推进另见 [`naming::next_index`] 的两条口径。
pub(super) async fn apiarist_branches(root: &Path) -> Result<Vec<String>> {
    let pattern = format!("refs/heads/{}*", naming::BRANCH_PREFIX);
    let out = run_git(
        Some(root),
        &["for-each-ref", "--format=%(refname:short)", &pattern],
        GIT_TIMEOUT,
    )
    .await?
    .expect_ok("读取分支列表")?;
    Ok(out
        .stdout
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect())
}

/// 跑一次 `git worktree add -b <branch> <path> <base>`。
///
/// 路径父目录（`<data_dir>/worktrees/<project-id>`）先建好：`git worktree add`
/// 只负责最后一段，不负责多级父目录。
pub(super) async fn create_once(
    root: &Path,
    project_id: &str,
    index: u32,
    base: &str,
) -> Result<GitOut> {
    let path: PathBuf = naming::worktree_path(project_id, index);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("创建工作区父目录失败：{}", parent.display()))?;
    }
    let branch = naming::branch_name(index);
    let path_str = path.to_string_lossy().to_string();
    run_git(
        Some(root),
        &["worktree", "add", "-b", &branch, &path_str, base],
        GIT_TIMEOUT,
    )
    .await
}
