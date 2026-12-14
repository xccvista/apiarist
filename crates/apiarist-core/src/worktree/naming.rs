//! worktree：目录名与分支名的生成与校验（ADR 0019 D3、spec §3）。
//!
//! 名字全部由内核生成，调用方不能指定。本文件是这条约束的落点：生成、编号推进、
//! 以及「调用方递回来的路径是不是内核建的」这三件事都在这里判定。

use std::path::{Path, PathBuf};

use crate::tools::canonical;

/// apiarist worktree 的分支名前缀；编号解析与生成都按它切分。
pub const BRANCH_PREFIX: &str = "apiarist/wt-";
/// apiarist worktree 的目录名前缀。
pub const DIR_PREFIX: &str = "wt-";
/// 内核 worktree 根在 data_dir 下的目录名。
pub const WORKTREES_DIR: &str = "worktrees";
/// 名字长度上限：够放编号，又不至于让路径爆长。
pub const MAX_NAME_LEN: usize = 120;

/// 从已有分支名里取出下一个编号：**按整数**取 max + 1，空集从 1 起。
///
/// 两个必须遵守的口径（2026-12-07 在 git 2.53.0 上实测）：
///
/// 1. **查分支引用，不查工作区列表**。`remove` 保留分支，而
///    `git worktree list --porcelain` 只列已检出的工作区——已移除工作区的分支不在
///    其中，用它算编号会撞上「分支已存在」，`git worktree add -b` 直接失败。
/// 2. **按整数解析，不按字符串比**。同时存在 `apiarist/wt-3` 与 `apiarist/wt-12` 时，
///    字符串排序会给出 `wt-3` 为最大 → 算出 `wt-4`，与既有分支撞名。
pub fn next_index(branch_names: &[String]) -> u32 {
    branch_names
        .iter()
        .filter_map(|b| b.strip_prefix(BRANCH_PREFIX))
        .filter_map(|rest| rest.parse::<u32>().ok())
        .max()
        .map_or(1, |m| m.saturating_add(1))
}

/// 编号 → 分支名（`apiarist/wt-<n>`）。
pub fn branch_name(index: u32) -> String {
    format!("{BRANCH_PREFIX}{index}")
}

/// 编号 → 目录名（`wt-<n>`）。
pub fn dir_name(index: u32) -> String {
    format!("{DIR_PREFIX}{index}")
}

/// 某个项目的 worktree 根：`<data_dir>/worktrees/<project-id>`。
///
/// 放在内核数据目录而不是用户项目目录里，是为了绕开跨会话写硬边界
/// （ADR 0019 D3 的三条论证）；副作用是用户项目目录保持洁净。
pub fn worktrees_root(project_id: &str) -> PathBuf {
    crate::paths::data_dir()
        .join(WORKTREES_DIR)
        .join(project_id)
}

/// 某个项目某个编号的 worktree 路径。
pub fn worktree_path(project_id: &str, index: u32) -> PathBuf {
    worktrees_root(project_id).join(dir_name(index))
}

/// 目录名安全校验：拒绝空名、超长、路径分隔符、盘符、`..` 与控制字符。
///
/// 口径对齐 `capability::manifest::is_relative_safe_path`（拒绝绝对路径、盘符、
/// `..`、控制字符），差别是这里**不允许**任何分隔符——目录名永远是单段。
pub fn is_safe_dir_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && !name.contains('/')
        && !name.contains('\\')
        && !name.contains(':')
        && !name.contains("..")
        && !name.chars().any(|c| c.is_control())
}

/// 分支名安全校验（**词法部分**）：拒绝空名、超长、`..`、控制字符、首尾斜杠与
/// 连续斜杠。ref 格式的最终判定交给 `git check-ref-format`（见 `primitives`）。
pub fn is_safe_branch_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && !name.starts_with('/')
        && !name.ends_with('/')
        && !name.contains("..")
        && !name.contains("//")
        && !name.chars().any(|c| c.is_control())
}

/// 调用方递回来的路径是否落在「内核为该项目生成的 worktree」范围内。
///
/// `worktree/remove` 的入参是外部字符串，这是本能力唯一的越权面：不判死它，
/// 就等于允许调用方让内核 `git worktree remove` 掉任意目录。判据两条同时成立：
/// ① 路径在 `<data_dir>/worktrees/<project-id>/` 之内；② 最后一段是 `wt-<纯数字>`。
pub fn is_kernel_worktree(project_id: &str, target: &Path) -> bool {
    let root = canonical(&worktrees_root(project_id));
    let t = canonical(target);
    if !t.starts_with(&root) {
        return false;
    }
    t.file_name().and_then(|s| s.to_str()).is_some_and(|name| {
        name.strip_prefix(DIR_PREFIX)
            .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
    })
}
