//! 文件系统工具：读文件与列目录。

use crate::tools::auth::{denied, Authz};

use crate::tools::{arg_str, ToolEnv, ToolOutcome, DEFAULT_READ_LINES};

use anyhow::{anyhow, Result};

use serde_json::Value;

use tokio::sync::watch;

use super::*;

pub(crate) async fn read_file(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    args: &Value,
) -> Result<ToolOutcome> {
    let raw = arg_str(args, "path").ok_or_else(|| anyhow!("缺少 path"))?;
    let target = gate_path(&resolve(&env.working_dir, raw));
    match gate_fs(env, cancel_rx, &target, false, false).await? {
        Authz::Allowed(_) => {}
        Authz::Denied(reason) => return Ok(denied(reason, "读取目录外文件")),
        Authz::Cancelled => return Ok(ToolOutcome::cancelled()),
    }
    // C16：图片文件走「图像块」通道，而不是按文本解码（旧行为会报非法 UTF-8）。
    if let Some(mime) = crate::multimodal::mime_from_path(&target) {
        if let Ok(meta) = std::fs::metadata(&target) {
            if meta.is_file() {
                let img = crate::multimodal::prepare_file(&target, mime)
                    .map_err(|e| anyhow!("读取图片失败：{e}"))?;
                let note = format!(
                    "（图片已作为图像附加：{}，{}×{}，约 {} tokens）",
                    target
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| target.display().to_string()),
                    img.width,
                    img.height,
                    crate::multimodal::estimate_tokens(img.width, img.height),
                );
                return Ok(ToolOutcome::ok(note).with_images(vec![img]));
            }
        }
    }
    let text = std::fs::read_to_string(&target)
        .map_err(|e| anyhow!("读取 {} 失败：{e}", target.display()))?;
    let offset = args
        .get("offset")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .max(1) as usize;
    let limit = args
        .get("limit")
        .and_then(|v| v.as_u64())
        .unwrap_or(DEFAULT_READ_LINES as u64) as usize;
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    let start = (offset - 1).min(total);
    let end = start.saturating_add(limit).min(total);
    // T0b：每行加实际行号前缀 `N→ `（空行只出 `N→`）；前缀只进工具结果文本，不进存储/审计。
    let body = lines[start..end]
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let no = start + i + 1;
            if line.is_empty() {
                format!("{no}→")
            } else {
                format!("{no}→ {line}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let note = if end < total || start > 0 {
        format!("\n…（共 {total} 行，显示第 {}–{} 行）", start + 1, end)
    } else {
        format!("\n（共 {total} 行）")
    };
    Ok(ToolOutcome::ok(format!("{body}{note}")))
}

pub(crate) async fn list_dir(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    args: &Value,
) -> Result<ToolOutcome> {
    let raw = arg_str(args, "path").unwrap_or(".");
    let target = gate_path(&resolve(&env.working_dir, raw));
    match gate_fs(env, cancel_rx, &target, false, true).await? {
        Authz::Allowed(_) => {}
        Authz::Denied(reason) => return Ok(denied(reason, "列出目录外目录")),
        Authz::Cancelled => return Ok(ToolOutcome::cancelled()),
    }
    let mut entries: Vec<String> = Vec::new();
    let rd =
        std::fs::read_dir(&target).map_err(|e| anyhow!("列出 {} 失败：{e}", target.display()))?;
    for e in rd {
        let e = match e {
            Ok(e) => e,
            Err(_) => continue,
        };
        let meta = e.metadata().ok();
        let is_dir = meta.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        let size = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let kind = if is_dir { "dir " } else { "file" };
        entries.push(format!(
            "{kind} {:>10}  {}",
            size,
            e.file_name().to_string_lossy()
        ));
        if entries.len() >= 500 {
            entries.push("…（超过 500 条，已截断）".into());
            break;
        }
    }
    entries.sort();
    if entries.is_empty() {
        entries.push("（空目录）".into());
    }
    Ok(ToolOutcome::ok(format!(
        "{}：\n{}",
        target.display(),
        entries.join("\n")
    )))
}
