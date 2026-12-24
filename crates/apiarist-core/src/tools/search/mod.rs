//! grep / glob 检索核心（T2/A7 路线 A，设计 §5.7）。
//!
//! 纯同步检索层：目录遍历（ignore 规则 + 敏感文件恒排除）、grep 三态输出与
//! limit/offset 分页、glob 排序与截断。工具接线（gate_fs 读档 / 参数解析 /
//! 文案渲染）在 `tool`，已由 MC5c 接入 `tools::execute` 与定义表。
//!
//! 语义契约（mcode 证据，§3.4 / §5.7）：
//! - grep 三 output_mode（files_with_matches 默认 / content 带 1 起行号 / count）；
//! - `literal` 开关把 pattern 当字面量；
//! - limit/offset 分页，续读游标 `next_offset`（保留全部搜索参数由接线层消费）；
//! - 敏感文件**恒排除**（内核强制，`include_ignored` 也绕不开）；
//! - 默认排除 .gitignore 命中项与依赖/构建/缓存目录；
//! - 越界 offset 返回空 entries + `no_entries_here` 标注（不是静默空结果）；
//! - glob 默认 200 上限，`sort=modified` 按 mtime 降序（截断时保住最新文件）。

mod glob;
mod grep;
mod ignore_rules;
mod tool;

use std::path::Path;

/// 相对 root 的 POSIX 路径（Windows 分隔符统一为 `/`；无相对关系时用原路径）。
pub(super) fn rel_posix(root: &Path, path: &Path) -> String {
    let stripped = path.strip_prefix(root).unwrap_or(path);
    stripped.to_string_lossy().replace('\\', "/")
}

#[cfg(test)]
mod tests;

// 不做类型再导出：模块收窄为 pub(crate) 后，lib 构建里无人消费的 pub use 会吃
// unused_imports；子树内（tool.rs / tests）一律走模块路径直达。
pub(crate) use tool::{glob_tool, grep_tool};
