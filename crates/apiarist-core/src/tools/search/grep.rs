//! grep 检索核心（设计 §5.7）：三 output_mode + literal 开关 + limit/offset 分页。
//!
//! 纯同步函数，不碰 ToolEnv / 授权。敏感文件与依赖目录恒排除（walk 级过滤）。

use crate::tools::search::ignore_rules::{base_builder, is_dependency_dir, is_sensitive};
use anyhow::{anyhow, Result};
use globset::GlobSet;
use regex::Regex;
use std::path::Path;

/// grep 输出模式（mcode 三态）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GrepOutputMode {
    /// 只回命中文件路径（默认）。
    #[default]
    FilesWithMatches,
    /// 每行命中带 1 起行号与行内容。
    Content,
    /// 每文件命中行数计数。
    Count,
}

/// grep 请求参数。
#[derive(Debug, Clone)]
pub struct GrepRequest<'a> {
    /// 搜索模式（默认正则；`literal = true` 时按字面量）。
    pub pattern: &'a str,
    /// 字面量开关（pattern 含正则元字符时不炸）。
    pub literal: bool,
    /// 搜索路径：目录或单个文件。
    pub root: &'a Path,
    /// glob 过滤（只搜匹配的文件，相对 root 的路径形态）。
    pub glob_filter: Option<&'a str>,
    /// 输出模式（默认 FilesWithMatches）。
    pub output_mode: GrepOutputMode,
    /// 本页最多条目数（None = 不限制）。
    pub limit: Option<usize>,
    /// 跳过前 offset 个条目（分页游标）。
    pub offset: usize,
    /// 放回 .gitignore 命中项与隐藏文件；敏感文件与依赖目录仍恒排除。
    pub include_ignored: bool,
}

/// 一条 grep 结果条目。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrepEntry {
    /// 相对 root 的路径（POSIX 分隔符）。
    pub path: String,
    /// 1 起行号（Content 态有值；FilesWithMatches / Count 态为 None）。
    pub line: Option<usize>,
    /// 行内容（Content 态有值）。
    pub text: Option<String>,
    /// 该文件命中行数（Count 态有值）。
    pub count: Option<usize>,
}

/// grep 结果。
#[derive(Debug, Clone, Default)]
pub struct GrepOutcome {
    /// 本页条目。
    pub entries: Vec<GrepEntry>,
    /// 还有未返回条目时给出续读游标（接线层续读必须保留全部搜索参数）。
    pub next_offset: Option<usize>,
    /// 总命中条目数（分页前）。
    pub total: usize,
    /// offset 越界（超过总命中）标注：空 entries 不是「全局无匹配」，
    /// 而是「此处没有条目」（§5.7：否则模型误判全局无匹配）。
    pub no_entries_here: bool,
}

/// 执行一次 grep 检索（同步纯函数）。
pub fn grep(req: &GrepRequest) -> Result<GrepOutcome> {
    let pattern = if req.literal {
        regex::escape(req.pattern)
    } else {
        req.pattern.to_string()
    };
    let re = Regex::new(&pattern).map_err(|e| anyhow!("正则无法解析：{e}"))?;

    let filter = match req.glob_filter {
        Some(g) => Some(
            GlobSet::new(&[globset::Glob::new(g).map_err(|e| anyhow!("glob 模式无法解析：{e}"))?])
                .map_err(|e| anyhow!("glob 模式无法解析：{e}"))?,
        ),
        None => None,
    };

    let mut all: Vec<GrepEntry> = Vec::new();
    if req.root.is_file() {
        // 单文件搜索根（复核修复）：WalkBuilder 只按目录遍历，单文件直接扫该文件，
        // 敏感文件与依赖目录仍恒排除；路径条目用文件名，由接线层改写成相对工作目录。
        let name = req
            .root
            .file_name()
            .map(|n| n.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let parent = req
            .root
            .parent()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();
        let included = match &filter {
            Some(f) => f.is_match(&name),
            None => true,
        };
        if !is_sensitive(&name) && !is_dependency_dir(&parent) && included {
            if let Ok(found) = scan_path(req.root, &re, &name, req.output_mode) {
                all.extend(found);
            }
        }
    } else {
        let walker = base_builder(req.root, req.include_ignored).build();
        for entry in walker {
            let entry = match entry {
                Ok(e) => e,
                Err(_) => continue,
            };
            if !entry.file_type().is_some_and(|t| t.is_file()) {
                continue;
            }
            let rel = rel_posix(req.root, entry.path());
            if let Some(f) = &filter {
                if !f.is_match(&rel) {
                    continue;
                }
            }
            match scan_path(entry.path(), &re, &rel, req.output_mode) {
                Ok(found) => all.extend(found),
                Err(_) => continue, // 不可读 / 二进制文件跳过，不中断整体检索
            }
        }
    }

    Ok(paginate(all, req.offset, req.limit))
}

/// 扫描单个文件路径，按输出模式产出条目。
fn scan_path(path: &Path, re: &Regex, rel: &str, mode: GrepOutputMode) -> Result<Vec<GrepEntry>> {
    let bytes = std::fs::read(path)?;
    if bytes.contains(&0) {
        return Ok(Vec::new()); // 二进制文件跳过
    }
    let text = String::from_utf8_lossy(&bytes);
    match mode {
        GrepOutputMode::FilesWithMatches => {
            let hit = text.lines().any(|l| re.is_match(l));
            Ok(if hit {
                vec![GrepEntry {
                    path: rel.to_string(),
                    line: None,
                    text: None,
                    count: None,
                }]
            } else {
                Vec::new()
            })
        }
        GrepOutputMode::Content => Ok(text
            .lines()
            .enumerate()
            .filter(|(_, l)| re.is_match(l))
            .map(|(i, l)| GrepEntry {
                path: rel.to_string(),
                line: Some(i + 1),
                text: Some(l.to_string()),
                count: None,
            })
            .collect()),
        GrepOutputMode::Count => {
            let n = text.lines().filter(|l| re.is_match(l)).count();
            Ok(if n > 0 {
                vec![GrepEntry {
                    path: rel.to_string(),
                    line: None,
                    text: None,
                    count: Some(n),
                }]
            } else {
                Vec::new()
            })
        }
    }
}

/// 分页：offset 越界 → 空 entries + no_entries_here 标注；limit 截断 → next_offset。
fn paginate(all: Vec<GrepEntry>, offset: usize, limit: Option<usize>) -> GrepOutcome {
    let total = all.len();
    if total == 0 {
        return GrepOutcome::default();
    }
    if offset >= total {
        return GrepOutcome {
            entries: Vec::new(),
            next_offset: None,
            total,
            no_entries_here: true,
        };
    }
    let end = match limit {
        Some(l) => (offset + l).min(total),
        None => total,
    };
    let entries = all[offset..end].to_vec();
    let next_offset = if end < total { Some(end) } else { None };
    GrepOutcome {
        entries,
        next_offset,
        total,
        no_entries_here: false,
    }
}

/// 相对 root 的 POSIX 路径。
fn rel_posix(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| path.to_string_lossy().replace('\\', "/"))
}
