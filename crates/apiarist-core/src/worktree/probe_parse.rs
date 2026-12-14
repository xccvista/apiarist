//! worktree：git 输出的纯函数解析。
//!
//! 全部是 `&str → 结构` 的纯函数，**不调 git**：单测用字符串 fixture 就能覆盖全部
//! 边界（空输出、unborn 分支、detached HEAD、块要素缺失），不必在测试里造仓库。
//! 真 git 的端到端覆盖在 `tests/primitives_git.rs`。
//!
//! 解析口径对齐 `git worktree list --porcelain` 与 `git status --porcelain` 的实际
//! 输出形状（git 2.53.0 实测），不做任何「猜测式」补全。

use super::naming::BRANCH_PREFIX;
use super::types::WorktreeEntry;

/// porcelain 输出里工作区行的前缀。
const WORKTREE_LINE: &str = "worktree ";
/// porcelain 输出里 HEAD 行的前缀。
const HEAD_LINE: &str = "HEAD ";
/// porcelain 输出里分支行的前缀。
const BRANCH_LINE: &str = "branch ";
/// porcelain 输出里分支值的 ref 前缀。
const REFS_HEADS: &str = "refs/heads/";

/// 解析 `git worktree list --porcelain`，**只保留 apiarist 管理的 worktree**
/// （分支以 [`BRANCH_PREFIX`] 开头）。
///
/// 块之间以空行分隔，块内每行一个键值。要素不齐的块（detached HEAD 没有 `branch`、
/// bare 没有 `HEAD`）与分支不归 apiarist 管的块都跳过——apiarist 不会建那种工作区，
/// 混进来只会让调用方困惑。
///
/// `dirty` 不在 porcelain 输出里，这里恒为 `false`，由
/// [`crate::worktree::primitives::list_worktrees`] 补跑 `status` 后填入。
pub fn parse_worktree_list(stdout: &str) -> Vec<WorktreeEntry> {
    let mut out = Vec::new();
    let mut block = String::new();
    for line in stdout.lines() {
        if line.trim().is_empty() {
            flush_block(&mut block, &mut out);
            continue;
        }
        block.push_str(line);
        block.push('\n');
    }
    flush_block(&mut block, &mut out);
    out
}

/// 收束一个块：能解析成 apiarist 工作区就推进结果集。
fn flush_block(block: &mut String, out: &mut Vec<WorktreeEntry>) {
    if let Some(entry) = parse_block(block) {
        out.push(entry);
    }
    block.clear();
}

/// 解析 porcelain 的一个块；要素不齐或分支不归 apiarist 管时返回 `None`。
fn parse_block(block: &str) -> Option<WorktreeEntry> {
    let mut path: Option<String> = None;
    let mut head: Option<String> = None;
    let mut branch: Option<String> = None;
    for line in block.lines() {
        if let Some(v) = line.strip_prefix(WORKTREE_LINE) {
            path = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix(HEAD_LINE) {
            head = Some(v.trim().to_string());
        } else if let Some(v) = line.strip_prefix(BRANCH_LINE) {
            branch = v.trim().strip_prefix(REFS_HEADS).map(str::to_string);
        }
    }
    let (path, head, branch) = (path?, head?, branch?);
    if path.is_empty() || head.is_empty() || !branch.starts_with(BRANCH_PREFIX) {
        return None;
    }
    Some(WorktreeEntry {
        path,
        branch,
        head,
        dirty: false,
    })
}

/// `git status --porcelain` 的行数 = 未提交改动条数。
///
/// 每行一条改动（` M f`、`?? n`、`D  g` …），空行不计。口径就是 git 自己的行数：
/// 重命名在 porcelain 里是一行带 ` -> ` 的记录，不拆成两行。
pub fn count_status_lines(stdout: &str) -> u64 {
    let n = stdout.lines().filter(|l| !l.trim().is_empty()).count();
    // usize → u64 在任何平台上都不会截断（usize ≤ u64）；用 try_from 只为免掉 `as`。
    u64::try_from(n).unwrap_or_default()
}

/// 取单行命令的首行非空输出；空输出 → `None`。
///
/// 用于 `symbolic-ref --short HEAD` 与 `rev-parse HEAD`：unborn 分支（刚 `git init`、
/// 零提交）上二者都非零退出且无输出，调用方按 `None` 处理而**不是**当失败
/// （ADR 0019 D2）。
pub fn first_line(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}
