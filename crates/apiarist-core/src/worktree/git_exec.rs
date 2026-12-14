//! worktree：git 子进程执行层。
//!
//! 所有子进程都是**固定 argv**：不经 shell、不走 `tools::shell_invocation`。
//! 理由是参数全部由内核常量与内核生成的编号拼成，调用方无法注入命令文本；
//! 引入 shell 语义只会白白扩大注入面。（对比 `worker/command.rs:61` 之所以走
//! shell 解析，是因为那里的命令文本来自用户/模型。）
//!
//! 另两条口径：
//!
//! - **退出码非零不算启动失败**，由 [`GitOut::code`] 承载，调用方自己决定算不算
//!   失败（对齐 `worker/command.rs:51-52` 的既有口径）；只有「git 跑不起来 /
//!   超时」才是 [`GitErr`]。
//! - 每条命令**独立超时**，超时即终止子进程，不重试（重试只会让调用方等更久）。

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use anyhow::Result;

use super::probe_parse::count_status_lines;
use crate::state::Store;

/// 原语的统一超时：worktree 操作都是本地文件系统动作，30s 足够。
pub(super) const GIT_TIMEOUT: Duration = Duration::from_secs(30);
/// `git --version`：只判断可执行文件在不在，给最短超时。
pub(super) const T_VERSION: Duration = Duration::from_secs(3);
/// `status --porcelain` 在大仓上最慢，单独放宽。
pub(super) const T_STATUS: Duration = Duration::from_secs(10);
/// 合并可能触发大仓三方合并，给比原语更宽的窗口。
pub(super) const T_MERGE: Duration = Duration::from_secs(120);

/// git 子进程的三种**启动级**失败。不含「非零退出」（见模块文档）。
#[derive(Debug)]
pub(super) enum GitErr {
    /// 找不到 git 可执行文件。
    NotFound,
    /// 超时，子进程已终止。
    Timeout,
    /// 其他启动失败（权限、参数等）。
    Spawn(String),
}

/// 一次 git 调用的结果。
#[derive(Debug)]
pub(super) struct GitOut {
    /// 退出码；被信号终止时为 `None`。
    pub code: Option<i32>,
    /// stdout（已 trim）。
    pub stdout: String,
    /// stderr（已 trim）：只进日志与错误文案，不进返回体。
    pub stderr: String,
}

impl GitOut {
    /// 退出码是否为 0。
    pub(super) fn ok(&self) -> bool {
        self.code == Some(0)
    }

    /// 把非零退出转成中文错误文案（stderr 优先，为空时回落到退出码）。
    pub(super) fn expect_ok(self, what: &str) -> Result<Self> {
        if self.ok() {
            return Ok(self);
        }
        let code = self
            .code
            .map(|c| c.to_string())
            .unwrap_or_else(|| "信号终止".to_string());
        let reason = if self.stderr.is_empty() {
            format!("退出码 {code}")
        } else {
            self.stderr.clone()
        };
        anyhow::bail!("{what}失败：{reason}")
    }
}

/// 跑一次 git。`cwd` 为 `None` 时不加 `-C`（用于 `git --version`）。
pub(super) async fn git(
    cwd: Option<&Path>,
    args: &[&str],
    timeout: Duration,
) -> Result<GitOut, GitErr> {
    let mut cmd = tokio::process::Command::new("git");
    if let Some(dir) = cwd {
        cmd.arg("-C").arg(dir);
    }
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // 清除 git 环境变量注入面：pre-commit 钩子与父 shell 会带 `GIT_DIR` /
    // `GIT_INDEX_FILE` 等，它们会让 `git -C <repo>` 改去操作别的仓库（实测：钩子内
    // 跑集成测试时 worktree add 报「.git/index 不是目录」）。内核的 git 调用永远
    // 只认 `-C` 指定的仓库，这些环境变量一律不继承。
    for key in [
        "GIT_DIR",
        "GIT_INDEX_FILE",
        "GIT_WORK_TREE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_COMMON_DIR",
        "GIT_PREFIX",
    ] {
        cmd.env_remove(key);
    }
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW

    match tokio::time::timeout(timeout, cmd.output()).await {
        Err(_) => Err(GitErr::Timeout),
        Ok(Err(e)) => Err(classify_spawn(e)),
        Ok(Ok(out)) => Ok(GitOut {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).trim().to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
        }),
    }
}

/// 启动失败分类：只有「找不到可执行文件」映射成 [`GitErr::NotFound`]，
/// 其余一律带上原始错误文案，便于用户自查（权限、参数、仓库锁等）。
fn classify_spawn(e: std::io::Error) -> GitErr {
    if e.kind() == std::io::ErrorKind::NotFound {
        GitErr::NotFound
    } else {
        GitErr::Spawn(e.to_string())
    }
}

/// 项目的 `root_dir`；`Ok(None)` = 项目不存在或没配根目录（**不是**错误）。
pub(super) fn project_root(store: &Store, project_id: &str) -> Result<Option<PathBuf>> {
    let row = store.get_project(project_id)?;
    Ok(row
        .and_then(|p| p.root_dir)
        .filter(|d| !d.trim().is_empty())
        .map(PathBuf::from))
}

/// 把 [`GitErr`] 翻成面向用户的中文文案（ADR 0019 D2 的降级口径）。
pub(super) fn git_err_message(e: GitErr) -> String {
    match e {
        GitErr::NotFound => "未检测到 git，worktree 隔离不可用".to_string(),
        GitErr::Timeout => "git 命令超时，已终止".to_string(),
        GitErr::Spawn(detail) => format!("启动 git 失败：{detail}"),
    }
}

/// 跑一次 git 并把启动级失败翻成 `anyhow` 错误（调用方不必再 match [`GitErr`]）。
pub(super) async fn run_git(
    cwd: Option<&Path>,
    args: &[&str],
    timeout: Duration,
) -> Result<GitOut> {
    git(cwd, args, timeout)
        .await
        .map_err(|e| anyhow::anyhow!(git_err_message(e)))
}

/// 项目的 `root_dir`，且必须是个真实目录；否则给中文错误。
pub(super) fn require_root(store: &Store, project_id: &str) -> Result<PathBuf> {
    let Some(root) = project_root(store, project_id)? else {
        anyhow::bail!("该项目未配置根目录，无法使用 worktree 隔离");
    };
    if !root.is_dir() {
        anyhow::bail!("项目根目录不存在：{}", root.display());
    }
    Ok(root)
}

/// 某目录的未提交改动条数；git 报错时如实上抛（调用方自己决定要不要降级）。
pub(super) async fn dirty_count_of(dir: &Path) -> Result<u64> {
    let out = run_git(Some(dir), &["status", "--porcelain"], T_STATUS).await?;
    if !out.ok() {
        anyhow::bail!("读取工作区状态失败：{}", out.stderr);
    }
    Ok(count_status_lines(&out.stdout))
}

/// 仓库当前 HEAD 的 commit；unborn 分支（零提交）时 `head` 为空串。
pub(super) async fn head_of(root: &Path) -> Result<String> {
    let out = run_git(Some(root), &["rev-parse", "HEAD"], GIT_TIMEOUT).await?;
    Ok(if out.ok() { out.stdout } else { String::new() })
}
