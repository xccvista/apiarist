//! 工具输出超限归档（A3）：超限全文落盘，上下文只留「首尾预览 + 字节数 + 归档路径」。
//!
//! 旧行为是 24K 硬截断——中段内容永久丢失，模型需要时无从回取。现在全文归档到
//! `<状态库目录>/tool-archive/`，上下文换成首尾预览 + 归档路径（可回取引用）；
//! 续读指引的范本是检索侧分页尾注（`search/tool.rs::pagination_footer`）。
//! 归档根经 [`Store::data_dir`] 派生：测试把库开在临时目录时归档也落临时目录，
//! 不碰真实数据目录、不改进程级环境变量（与 `orchestrator::workspace_dir` 同口径）。
//!
//! 收口点在 `tools::execute` 唯一漏斗（而非 [`crate::tools::ToolOutcome`] 构造器）：
//! 构造器不截断，全部工具结果（含 MCP 兜底）经漏斗统一收口后才落库进上下文。

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::logging::LogErr;
use crate::state::Store;

use super::ToolOutcome;

/// 单条工具输出进入模型上下文前的字符上限（沿用旧值，不变）。
pub(crate) const MAX_OUTPUT: usize = 24000;
/// 超限预览保留的头段字符数。
const PREVIEW_HEAD_CHARS: usize = 16000;
/// 超限预览保留的尾段字符数（头 + 尾 = [`MAX_OUTPUT`]，上下文成本不高于旧硬截断）。
const PREVIEW_TAIL_CHARS: usize = 8000;
/// 归档目录名（状态库目录下）。
const ARCHIVE_DIR: &str = "tool-archive";
/// 归档保留期：下次归档写入时顺带清理 mtime 超期的文件（best-effort）。
const ARCHIVE_TTL: Duration = Duration::from_secs(7 * 24 * 3600);

/// 归档根目录：`<状态库所在目录>/tool-archive`。
pub(crate) fn archive_root(store: &Store) -> PathBuf {
    store.data_dir().join(ARCHIVE_DIR)
}

/// 超限收口唯一入口（`tools::execute` 漏斗调用）：输出超限则归档并换成首尾预览。
pub(crate) fn cap_outcome(store: &Store, mut outcome: ToolOutcome) -> ToolOutcome {
    let output = std::mem::take(&mut outcome.output);
    outcome.output = cap_output(&archive_root(store), output);
    outcome
}

fn cap_output(root: &Path, output: String) -> String {
    if output.chars().count() <= MAX_OUTPUT {
        return output;
    }
    match archive_text(root, &output) {
        Ok(path) => oversize_preview(&output, Some(&path), None),
        Err(e) => {
            log::warn!("工具输出超限归档失败，仅保留首尾预览：{e}");
            oversize_preview(&output, None, Some(&e))
        }
    }
}

/// 全文写入 `root/{微秒时标}-{uuid}.txt`，返回归档路径；顺带清理过期归档。
///
/// 目录与文件落盘后即收紧到 0700 / 0600——工具输出可能含敏感内容，不依赖 umask。
pub(crate) fn archive_text(root: &Path, text: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(root)?;
    crate::paths::restrict_dir(root);
    prune_expired(root, ARCHIVE_TTL);
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_micros())
        .unwrap_or_default();
    let path = root.join(format!("{micros}-{}.txt", uuid::Uuid::new_v4()));
    std::fs::write(&path, text)?;
    crate::paths::restrict_file(&path);
    Ok(path)
}

/// UTF-8 安全保两头：按**字符数**取前 `head` 与后 `tail` 个字符，不撕裂多字节字符。
/// 文本不超过 head+tail 时返回 `(全文, 空)`。
pub(crate) fn head_tail(s: &str, head: usize, tail: usize) -> (String, String) {
    if s.chars().count() <= head.saturating_add(tail) {
        return (s.to_string(), String::new());
    }
    let h: String = s.chars().take(head).collect();
    let t: String = s
        .chars()
        .rev()
        .take(tail)
        .collect::<Vec<char>>()
        .into_iter()
        .rev()
        .collect();
    (h, t)
}

/// 组装超限输出的首尾预览。`path` = 归档文件；`None` 表示归档失败（`err` 为原因，
/// 文案显式标注「中段已丢失」——降级行为对模型透明，不假装可回取）。
fn oversize_preview(s: &str, path: Option<&Path>, err: Option<&std::io::Error>) -> String {
    let (head, tail) = head_tail(s, PREVIEW_HEAD_CHARS, PREVIEW_TAIL_CHARS);
    let retrievable = match path {
        Some(p) => format!(
            "完整内容已归档：{}，需要中段可用 read_file 传 path 与 offset/limit 续读",
            p.display()
        ),
        None => {
            let why = err.map(|e| e.to_string()).unwrap_or_default();
            format!("归档失败（{why}），中段内容已丢失")
        }
    };
    format!(
        "{head}\n…（输出超长已收口：共 {chars} 字符 / {bytes} 字节，此处仅保留前 {hn} 与后 {tn} 字符；{retrievable}）\n{tail}",
        chars = s.chars().count(),
        bytes = s.len(),
        hn = head.chars().count(),
        tn = tail.chars().count(),
    )
}

/// 清理 root 下 mtime 超过 ttl 的归档；单个文件失败只留痕，不阻断归档主流程。
fn prune_expired(root: &Path, ttl: Duration) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for entry in entries.flatten() {
        let expired = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|m| SystemTime::now().duration_since(m).ok())
            .is_some_and(|age| age > ttl);
        if expired {
            std::fs::remove_file(entry.path()).ignore_with_log("清理过期工具输出归档失败");
        }
    }
}

#[cfg(test)]
mod tests;
