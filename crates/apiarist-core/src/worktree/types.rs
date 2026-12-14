//! worktree：对外数据结构（ADR 0019 D2 / D3 / D9）。
//!
//! 这里只放跨模块共享的结构体与枚举；解析逻辑在 `probe_parse`，
//! 子进程调用在 `primitives`，探测编排在 `probe`。

use serde::Serialize;

/// 探测降级原因，封闭三值（ADR 0019 D2）。
///
/// 刻意不做成开放字符串：调用方（视图、CLI）要能穷举分支写降级文案，
/// 多一个值就多一处漏翻译。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DegradedReason {
    /// 机器上找不到 git 可执行文件。
    GitNotInstalled,
    /// 项目根目录不存在或不是目录。
    RootMissing,
    /// 目录存在但不是 git 工作树。
    NotARepository,
}

impl DegradedReason {
    /// 机器可读标识：进 [`ProbeOutcome::reason`] 与日志，**不改名**（视图按它分支）。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::GitNotInstalled => "git_not_installed",
            Self::RootMissing => "root_missing",
            Self::NotARepository => "not_a_repository",
        }
    }

    /// 面向用户的中文说明：直接进视图卡片，**不做错误码翻译**（仓内统一口径）。
    pub fn message(self) -> &'static str {
        match self {
            Self::GitNotInstalled => "未检测到 git，worktree 隔离不可用",
            Self::RootMissing => "项目根目录不存在或不是目录，无法探测 git",
            Self::NotARepository => "该项目目录不是 git 仓库，worktree 隔离不可用",
        }
    }
}

/// git 探测结果（ADR 0019 D2）。
///
/// `available = false` 时 `reason` 与 `message` 必非空；`available = true` 时二者恒为
/// `None`。`branch` / `head` 在 unborn 分支（刚 `git init`、零提交）上为 `None`，
/// 那是合法状态而不是失败。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProbeOutcome {
    /// 项目 git 是否可用。
    pub available: bool,
    /// 被探测的项目根目录，原样回填便于调用方对账。
    pub root_dir: String,
    /// 当前分支名（不含 `refs/heads/` 前缀）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// 基线 commit（`worktree/add` 就是从这里拉分支）。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// 工作区是否有未提交改动。
    pub dirty: bool,
    /// 未提交改动条数（`git status --porcelain` 的行数）。
    pub dirty_count: u64,
    /// 降级原因；`available = true` 时为 `None`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// 面向用户的中文说明；`available = true` 时为 `None`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl ProbeOutcome {
    /// 探测可用时的结果。
    pub fn ready(
        root_dir: impl Into<String>,
        branch: Option<String>,
        head: Option<String>,
        dirty_count: u64,
    ) -> Self {
        Self {
            available: true,
            root_dir: root_dir.into(),
            branch,
            head,
            dirty: dirty_count > 0,
            dirty_count,
            reason: None,
            message: None,
        }
    }

    /// 降级结果：三种原因共用同一形状（ADR 0019 D2）。
    pub fn degraded(root_dir: impl Into<String>, reason: DegradedReason) -> Self {
        Self {
            available: false,
            root_dir: root_dir.into(),
            branch: None,
            head: None,
            dirty: false,
            dirty_count: 0,
            reason: Some(reason.as_str().to_string()),
            message: Some(reason.message().to_string()),
        }
    }
}

/// 一个 worktree（`git worktree list --porcelain` 的一个块）。
///
/// `dirty` 不在 porcelain 输出里，由 [`crate::worktree::primitives::list_worktrees`]
/// 逐个工作区补跑 `status --porcelain` 填入；解析阶段恒为 `false`。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WorktreeEntry {
    /// 工作区绝对路径。
    pub path: String,
    /// 分支名（不含 `refs/heads/` 前缀）。
    pub branch: String,
    /// 检出的 commit。
    pub head: String,
    /// 该工作区是否有未提交改动。
    pub dirty: bool,
}

/// `worktree/add` 的回执（ADR 0019 D5：脏基线允许建，但必须显式回执）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddReport {
    /// 新建的工作区。
    pub worktree: WorktreeEntry,
    /// 需要让调用方看见的警告；基线干净时为空数组。
    pub warnings: Vec<String>,
}

/// `worktree/remove` 的回执。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoveReport {
    /// 被移除的工作区路径。
    pub path: String,
    /// 分支是否被保留（未合并的分支一律保留，不 `-D`）。
    pub branch_kept: bool,
    /// 面向用户的提示，说明分支去向。
    pub message: String,
}

/// `git merge --no-ff` 的执行回执（只在人工批准之后产生）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeReport {
    /// 是否合并成功。
    pub ok: bool,
    /// 合并产生的 commit；失败或冲突时为 `None`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub merge_commit: Option<String>,
    /// 冲突文件列表；无冲突时为空。
    pub conflicted_files: Vec<String>,
    /// 失败时的中文说明；成功时为 `None`。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
