//! worktree：并发 agent 任务的 git worktree 隔离（ADR 0019）。
//!
//! 模块分工：
//! - [`types`]：对外数据结构；
//! - [`naming`]：目录名 / 分支名生成与校验（越权判定的落点）；
//! - [`probe_parse`]：git 输出的纯函数解析（单测主战场，不调 git）；
//! - [`git_exec`]：固定 argv 的子进程执行层与超时；
//! - [`probe`]：探测编排 + 进程内缓存；
//! - [`primitives`]：`add` / `list` / `remove` / `merge` 四个原语；
//! - [`commit`]：把任务工作区的改动提交回它自己的分支（编排隔离收尾用）；
//! - [`merge_request`]：合并的审批申请登记与批准后执行（ADR 0019 D6）。
//! - [`asset`] / [`manifest`]：第一方 plugin 能力位（静态治理抽屉卡片）。
//!
//! 为什么是顶层模块而不是挂在 `tools` / `worker` / `endpoint` 之下：这三方都要用它，
//! 挂在任何一家下面都会造成反向依赖。
//!
//! 隔离层（`gate_fs` / `is_other_session` / `write_intents`）**零改动**：worktree 落在
//! `<data_dir>/worktrees/` 下，任何会话目录都不可能覆盖它（ADR 0019 D3 / D4）。

pub mod asset;
mod commit;
mod create;
pub mod manifest;
pub mod merge_request;
pub mod naming;
pub mod primitives;
pub mod probe;
pub mod probe_parse;
pub mod types;

mod git_exec;

/// `scopes.isolation` 的取值之一（v27）：每个子任务执行前开一个 worktree 并绑成
/// worker 的工作目录。另一取值是字面量 `"none"`（默认，接入隔离前的既有行为）。
///
/// 常量放在 worktree 域而不是 state：state 是最底层，不反向依赖本模块；
/// 取值校验在 `Store::create_scope`，那里用的是字面量。
pub const ISOLATION_WORKTREE: &str = "worktree";

pub use asset::ensure_worktree_capability;
pub use commit::{changed_files, commit_worktree};
pub use primitives::add_worktree;
pub use types::{
    AddReport, DegradedReason, MergeReport, ProbeOutcome, RemoveReport, WorktreeEntry,
};

#[cfg(test)]
mod tests;
