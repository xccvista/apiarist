//! glob 检索核心（设计 §5.7）：模式匹配 + sort=modified 截断保最新 + 默认 200 上限。
//!
//! 纯同步函数，不碰 ToolEnv / 授权。敏感文件与依赖目录恒排除（walk 级过滤）。

use crate::tools::search::ignore_rules::base_builder;
use anyhow::{anyhow, Result};
use globset::Glob;
use ignore::DirEntry;
use std::path::Path;

/// glob 默认上限（mcode：截断时保住最新文件）。
pub const GLOB_DEFAULT_LIMIT: usize = 200;

/// glob 排序方式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GlobSort {
    /// 遍历顺序（不排序）。
    #[default]
    None,
    /// 按 mtime 降序（截断时保住最新文件，§3.4）。
    Modified,
}

/// glob 请求参数。
#[derive(Debug, Clone)]
pub struct GlobRequest<'a> {
    /// glob 模式（相对 root 的路径形态）。
    pub pattern: &'a str,
    /// 搜索根目录。
    pub root: &'a Path,
    /// 排序方式（默认 None）。
    pub sort: GlobSort,
    /// 本页最多条目数（默认 200）。
    pub limit: Option<usize>,
    /// 跳过前 offset 个条目（分页游标）。
    pub offset: usize,
    /// 放回 .gitignore 命中项与隐藏文件；敏感文件与依赖目录仍恒排除。
    pub include_ignored: bool,
}

/// glob 结果。
#[derive(Debug, Clone, Default)]
pub struct GlobOutcome {
    /// 本页路径（相对 root，POSIX 分隔符）。
    pub paths: Vec<String>,
    /// 还有未返回条目时给出续读游标。
    pub next_offset: Option<usize>,
    /// 总命中数（分页前）。
    pub total: usize,
    /// offset 越界标注：空 paths 不是「无匹配」，而是「此处没有条目」。
    pub no_entries_here: bool,
}

/// 执行一次 glob 检索（同步纯函数）。
pub fn glob_search(req: &GlobRequest) -> Result<GlobOutcome> {
    let matcher = Glob::new(req.pattern)
        .map_err(|e| anyhow!("glob 模式无法解析：{e}"))?
        .compile_matcher();

    let walker = base_builder(req.root, req.include_ignored).build();
    let mut hits: Vec<(String, Option<std::time::SystemTime>)> = Vec::new();
    for entry in walker {
        let entry: DirEntry = match entry {
            Ok(e) => e,
            Err(_) => continue,
        };
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let rel = rel_posix(req.root, entry.path());
        if !matcher.is_match(&rel) {
            continue;
        }
        // mtime 读取失败的条目排最后且不报错（§5.7）。
        let mtime = entry.metadata().ok().and_then(|m| m.modified().ok());
        hits.push((rel, mtime));
    }

    if req.sort == GlobSort::Modified {
        // Reverse：mtime 降序（None 排最后）；sort_by_key 稳定，平局保持遍历序。
        hits.sort_by_key(|(_, mtime)| std::cmp::Reverse(*mtime));
    }

    let total = hits.len();
    if req.offset >= total {
        return Ok(GlobOutcome {
            paths: Vec::new(),
            next_offset: None,
            total,
            no_entries_here: true,
        });
    }
    let limit = req.limit.unwrap_or(GLOB_DEFAULT_LIMIT);
    let end = (req.offset + limit).min(total);
    let paths: Vec<String> = hits[req.offset..end].iter().map(|h| h.0.clone()).collect();
    let next_offset = if end < total { Some(end) } else { None };
    Ok(GlobOutcome {
        paths,
        next_offset,
        total,
        no_entries_here: false,
    })
}

/// 相对 root 的 POSIX 路径。
fn rel_posix(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.to_string_lossy().replace('\\', "/"))
}
