//! worktree：任务工作区改动的取证与提交回分支。
//!
//! **为什么需要它**：编排的 worktree 隔离（ADR 0019 §3 遗留项）把 worker 的工作目录
//! 指进独立工作区，而合并走 `git merge --no-ff <branch>`——**未提交的改动不参与合并**。
//! worker 记不记得 commit 不可控（模型行为），所以由内核在任务执行收尾时统一提交，
//! 与「交付物必须落盘要有客观证据」同一条原则：不拿模型的自述当事实。
//!
//! **只提交、不合并**：合并仍须人工批准（ADR 0019 D6）。本模块不碰主线工作区。
//!
//! 提交身份固定为 `apiarist <apiarist@localhost>`：仓库没配 `user.email` 时 `git commit`
//! 会直接失败，而这条提交是内核行为、不是人的行为，用仓库身份反而谎报作者。

use std::path::Path;

use anyhow::Result;
use serde_json::{json, Value};

use super::git_exec::{dirty_count_of, head_of, run_git, GIT_TIMEOUT};
use super::primitives::record_audit;
use super::probe;
use crate::state::Store;

/// 提交身份（理由见模块文档末段）。
const IDENT: [&str; 4] = [
    "-c",
    "user.name=apiarist",
    "-c",
    "user.email=apiarist@localhost",
];

/// 把 `dir` 工作区的全部改动（含未跟踪文件）提交到它当前所在分支。
///
/// 工作区干净时是 no-op，返回 `None` 而**不是**错误——「这一轮没改东西」是正常结果。
/// 返回 `Some(commit)` 时 `commit` 是提交后的 HEAD。
///
/// # Errors
///
/// - `git add` / `git commit` 非零退出：如实上抛 stderr，不静默吞掉；
///   此时工作区原样保留，调用方（编排收尾）只记日志、不改任务结论。
pub async fn commit_worktree(
    store: &Store,
    project_id: &str,
    dir: &Path,
    task_id: &str,
    message: &str,
) -> Result<Option<String>> {
    if dirty_count_of(dir).await? == 0 {
        return Ok(None);
    }
    let mut add_args: Vec<&str> = IDENT.to_vec();
    add_args.extend(["add", "-A"]);
    run_git(Some(dir), &add_args, GIT_TIMEOUT)
        .await?
        .expect_ok("暂存工作区改动")?;

    // 暂存后仍可能为空（改动全被 .gitignore 吃掉）：这时 commit 会以
    // 「nothing to commit」非零退出，先问一句比事后解析 stderr 干净。
    let staged = run_git(Some(dir), &["diff", "--cached", "--quiet"], GIT_TIMEOUT).await?;
    if staged.ok() {
        return Ok(None);
    }

    let mut commit_args: Vec<&str> = IDENT.to_vec();
    // `--no-verify` 是必须的，不是偷懒：这条提交是**内核的记账行为**，不是人的提交。
    // 仓库配了 `core.hooksPath` 时（本仓 `.githooks/pre-commit` 要跑全套 cargo 门禁，
    // 耗时数分钟），钩子会把提交拖过 `GIT_TIMEOUT`（30s）直接掐断，worker 的产出就
    // 永远停在暂存区——2026-12-08 试点实测到过。
    // 门禁并没有因此被绕过：改动落回主线仍须人工合并，合并前照跑五条门禁。
    commit_args.extend(["commit", "--no-verify", "-m", message]);
    run_git(Some(dir), &commit_args, GIT_TIMEOUT)
        .await?
        .expect_ok("提交工作区改动")?;

    let commit = head_of(dir).await.unwrap_or_default();
    record_audit(
        store,
        "worktree.commit",
        json!({
            "projectId": project_id,
            "taskId": task_id,
            "worktreePath": dir.display().to_string(),
            "commit": commit,
            "message": message,
        }),
    );
    probe::invalidate(project_id);
    Ok(Some(commit))
}

/// 改动文件清单的条数上限：超出只列名字不附正文，避免核对器上下文被撑爆。
const MAX_ENTRIES: usize = 200;
/// 每个改动文件附带的正文开头字符数（与 `delivered_files` 同口径）。
const HEAD_CHARS: usize = 10_000;

/// 工作区相对 HEAD 的改动清单（文件名 + 状态 + 正文开头），作为「真改了代码」的客观证据。
///
/// **为什么不复用交付目录扫描**：worktree 隔离下工作目录是一整份仓库检出，扫目录会把
/// 几千个无关文件当成交付物塞进核对器。真正的证据是 git 看到的差异。
///
/// **为什么不用 `status --porcelain`**：它的 XY 状态列以空格开头（` M path`），而
/// [`run_git`] 对 stdout 做了 `trim()`——首行的前导空格会被吃掉，按固定偏移切路径就少
/// 一个字符（实测把 `readme.txt` 读成 `eadme.txt`）。改用两条各输出纯路径清单的命令，
/// 状态由「出自哪条」派生，不依赖列偏移。
///
/// git 跑不起来或工作区不是仓库时返回空表（调用方只是少一条证据，不该因此失败）。
pub async fn changed_files(dir: &Path) -> Vec<Value> {
    let mut paths: Vec<(String, &'static str)> = Vec::new();
    // 已跟踪改动（含已暂存与删除）：--no-renames 关掉重命名配对，避免 "old => new" 形态。
    let tracked = ["diff", "--name-only", "--no-renames", "HEAD"];
    if let Ok(out) = run_git(Some(dir), &tracked, GIT_TIMEOUT).await {
        if out.ok() {
            paths.extend(out.stdout.lines().map(|l| (l.to_string(), "M")));
        }
    }
    // 未跟踪新文件（尊重 .gitignore）。
    if let Ok(out) = run_git(
        Some(dir),
        &["ls-files", "--others", "--exclude-standard"],
        GIT_TIMEOUT,
    )
    .await
    {
        if out.ok() {
            paths.extend(out.stdout.lines().map(|l| (l.to_string(), "??")));
        }
    }

    let mut seen = std::collections::HashSet::new();
    let mut files: Vec<Value> = Vec::new();
    for (path, status) in paths {
        if path.is_empty() || files.len() >= MAX_ENTRIES || !seen.insert(path.clone()) {
            continue;
        }
        let head: String = std::fs::read_to_string(dir.join(&path))
            .map(|s| s.chars().take(HEAD_CHARS).collect())
            .unwrap_or_default();
        files.push(json!({ "name": path, "status": status, "head": head }));
    }
    files
}
