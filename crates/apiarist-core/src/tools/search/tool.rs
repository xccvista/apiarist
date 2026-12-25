//! grep / glob 工具主体（设计文档 §5.7）：参数解析 → gate_fs 读档 → 检索核心 →
//! 文案渲染。只读语义：目录内免授权、目录外走 gate_fs（与 read_file / list_dir
//! 一致）；敏感文件与依赖目录由检索核心恒排除（内核强制，接线层绕不开）。

use crate::tools::auth::{denied, Authz};
use crate::tools::fs::{gate_fs, gate_path, resolve};
use crate::tools::{arg_str, ToolEnv, ToolOutcome};
use anyhow::{anyhow, Result};
use serde_json::Value;
use tokio::sync::watch;

use super::glob::{glob_search, GlobRequest, GlobSort};
use super::grep::{grep, GrepOutputMode, GrepRequest};

/// grep 单页默认上限（与 glob 的 200 同档）：不设限则 next_offset 恒为 None，
/// 24000 字符输出截断会把「还有更多」吞成「全部结果」，模型无法续读（§5.7）。
const GREP_DEFAULT_LIMIT: usize = 200;

pub(crate) async fn grep_tool(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    args: &Value,
) -> Result<ToolOutcome> {
    let pattern = arg_str(args, "pattern").ok_or_else(|| anyhow!("缺少 pattern"))?;
    let raw = arg_str(args, "path").unwrap_or(".");
    let root = gate_path(&resolve(&env.working_dir, raw));
    match gate_fs(env, cancel_rx, &root, false, true).await? {
        Authz::Allowed(_) => {}
        Authz::Denied(reason) => return Ok(denied(reason, "检索目录外目录")),
        Authz::Cancelled => return Ok(ToolOutcome::cancelled()),
    }
    // 搜索路径支持目录或单个文件（复核修复）：不存在时给明确指引，不把文件误报成「不是目录」。
    if !root.exists() {
        return Ok(ToolOutcome::err(format!(
            "搜索路径不存在：{}（path 支持目录或单个文件，缺省为会话工作目录）",
            root.display()
        )));
    }
    let output_mode = match args.get("output_mode").and_then(|v| v.as_str()) {
        None | Some("files_with_matches") => GrepOutputMode::FilesWithMatches,
        Some("content") => GrepOutputMode::Content,
        Some("count") => GrepOutputMode::Count,
        Some(other) => {
            return Err(anyhow!(
                "output_mode 只支持 files_with_matches / content / count，收到：{other}"
            ));
        }
    };
    let req = GrepRequest {
        pattern,
        literal: args
            .get("literal")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        root: &root,
        glob_filter: arg_str(args, "glob"),
        output_mode,
        limit: Some(uarg(args, "limit", GREP_DEFAULT_LIMIT)),
        offset: uarg(args, "offset", 0),
        include_ignored: args
            .get("include_ignored")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    };
    let mut out = grep(&req)?;
    // 单文件搜索根：核心按文件名产出条目，这里改写为相对会话工作目录的显示路径
    // （目录外文件放行后保留核心返回的文件名），便于模型直接用于 read_file / edit_file。
    if root.is_file() {
        if let Ok(rel) = root.strip_prefix(&gate_path(&env.working_dir)) {
            let display = rel.to_string_lossy().replace('\\', "/");
            for e in &mut out.entries {
                e.path = display.clone();
            }
        }
    }
    // 条目按三态形态渲染：content 带行号（`路径:行号: 内容`）、count 带计数、
    // files_with_matches 只出路径——按字段有无分派，不重复携带 mode。
    let lines: Vec<String> = out
        .entries
        .iter()
        .map(|e| match (&e.line, &e.text, e.count) {
            (Some(no), Some(text), _) => format!("{}:{no}: {text}", e.path),
            (_, _, Some(c)) => format!("{}:{c}", e.path),
            _ => e.path.clone(),
        })
        .collect();
    Ok(ToolOutcome::ok(pagination_footer(
        &lines,
        out.total,
        out.next_offset,
        out.no_entries_here,
    )))
}

pub(crate) async fn glob_tool(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    args: &Value,
) -> Result<ToolOutcome> {
    let pattern = arg_str(args, "pattern").ok_or_else(|| anyhow!("缺少 pattern"))?;
    let raw = arg_str(args, "path").unwrap_or(".");
    let root = gate_path(&resolve(&env.working_dir, raw));
    match gate_fs(env, cancel_rx, &root, false, true).await? {
        Authz::Allowed(_) => {}
        Authz::Denied(reason) => return Ok(denied(reason, "检索目录外目录")),
        Authz::Cancelled => return Ok(ToolOutcome::cancelled()),
    }
    if !root.is_dir() {
        return Ok(ToolOutcome::err(format!(
            "搜索根目录不存在或不是目录：{}",
            root.display()
        )));
    }
    let sort = match args.get("sort").and_then(|v| v.as_str()) {
        None | Some("none") => GlobSort::None,
        Some("modified") => GlobSort::Modified,
        Some(other) => return Err(anyhow!("sort 只支持 none / modified，收到：{other}")),
    };
    let req = GlobRequest {
        pattern,
        root: &root,
        sort,
        // None = 检索核心默认 200（GLOB_DEFAULT_LIMIT）。
        limit: args
            .get("limit")
            .and_then(|v| v.as_u64())
            .map(|v| v as usize),
        offset: uarg(args, "offset", 0),
        include_ignored: args
            .get("include_ignored")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    };
    let out = glob_search(&req)?;
    Ok(ToolOutcome::ok(pagination_footer(
        &out.paths,
        out.total,
        out.next_offset,
        out.no_entries_here,
    )))
}

/// 分页尾注（§5.7）：越界 offset 显式说「此处没有条目」——空结果不是「全局
/// 无匹配」，否则模型误判；有续读游标时给出 offset 并强调保留其余搜索参数。
fn pagination_footer(
    lines: &[String],
    total: usize,
    next_offset: Option<usize>,
    no_entries_here: bool,
) -> String {
    let head = if no_entries_here {
        format!(
            "offset 越界：此处没有条目（共 {total} 条）。这不是全局无匹配——请调小 offset 或核对搜索参数。"
        )
    } else if lines.is_empty() {
        "无匹配。".to_string()
    } else {
        lines.join("\n")
    };
    let tail = match next_offset {
        Some(next) => format!(
            "\n（共 {total} 条，本页 {} 条；续读传 offset={next}，保留其余搜索参数）",
            lines.len()
        ),
        None if !lines.is_empty() => format!("\n（共 {total} 条）"),
        None => String::new(),
    };
    format!("{head}{tail}")
}

/// 读取非负整数参数（缺失或非法用默认值）。
fn uarg(args: &Value, key: &str, default: usize) -> usize {
    args.get(key)
        .and_then(|v| v.as_u64())
        .map(|v| v as usize)
        .unwrap_or(default)
}
