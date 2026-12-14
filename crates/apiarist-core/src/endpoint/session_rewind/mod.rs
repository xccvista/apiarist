//! /rewind（D3）：会话回滚——按 revision 删除消息后缀，并把被覆盖的文件
//! 从快照台账还原回覆盖前内容。
//!
//! 单一实现：斜杠命令 `/rewind` 与 RPC `session/rewind` 都走本模块。
//! 命令侧的编号（第 N 条用户消息）在这里换算成 revision；RPC 侧直接给 revision。

use anyhow::{anyhow, Result};
use std::path::Path;
use std::sync::Arc;

use crate::state::{FileSnapshotRow, SessionRow, Store};
use crate::sync_ext::MutexExt;

use super::*;

/// 预览截断长度（字符）：边界清单里只放得下一行摘要。
const PREVIEW_CHARS: usize = 40;

/// 可回滚边界视图：序号（1 起，命令侧用）+ revision + 首行预览。
pub(crate) struct RewindPointView {
    pub index: usize,
    pub revision: i64,
    pub preview: String,
}

/// 回滚结果报告：删了多少消息、还原了哪些文件、哪些快照缺失、哪些新建文件只提示。
#[derive(Debug, Clone)]
pub(crate) struct RewindReport {
    pub target_revision: i64,
    pub deleted_messages: usize,
    pub restored: Vec<String>,
    pub missing_snapshots: Vec<String>,
    pub created_files: Vec<String>,
}

/// 列出可回滚边界（用户消息，revision 升序）。
pub(crate) fn list_rewind_points(
    app: &Arc<App>,
    sess: &SessionRow,
) -> Result<Vec<RewindPointView>> {
    let points = app.store.rewind_points(&sess.id)?;
    Ok(points
        .into_iter()
        .enumerate()
        .map(|(i, p)| RewindPointView {
            index: i + 1,
            revision: p.revision,
            preview: preview_of(&p.content),
        })
        .collect())
}

/// 取首行、去首尾空白、按字符截断到 [`PREVIEW_CHARS`]。
pub(crate) fn preview_of(content: &str) -> String {
    let first_line = content.lines().next().unwrap_or("").trim();
    if first_line.chars().count() <= PREVIEW_CHARS {
        return first_line.to_string();
    }
    let head: String = first_line.chars().take(PREVIEW_CHARS).collect();
    format!("{head}…")
}

/// 命令与 RPC 的共同入口：活跃轮拒绝（回滚会删掉正在写的消息），然后进核心。
pub(crate) fn execute_rewind(
    app: &Arc<App>,
    sess: &SessionRow,
    target_revision: i64,
) -> Result<RewindReport> {
    anyhow::ensure!(
        !run_active(&app.runs.lock_recover(), &sess.id),
        "会话正在生成，无法回滚；请先停止（session/cancel）"
    );
    rewind_session(&app.store, &sess.id, target_revision)
}

/// 回滚核心（不依赖 App，便于直测）：先还原文件，再删消息与快照台账。
///
/// 顺序是刻意的——还原失败时消息还没删，重试同一目标即可；反过来先删消息
/// 再还原失败，文件就再也对不上账了。
pub(crate) fn rewind_session(
    store: &Store,
    session_id: &str,
    target_revision: i64,
) -> Result<RewindReport> {
    anyhow::ensure!(target_revision >= 1, "回滚版本号须 ≥ 1");
    let created_files = created_files_since(store, session_id, target_revision)?;
    let snapshots = store.list_file_snapshots(session_id, target_revision)?;
    let (restored, missing_snapshots) = restore_snapshots(&snapshots)?;
    let deleted_messages = store.delete_messages_from(session_id, target_revision)?;
    Ok(RewindReport {
        target_revision,
        deleted_messages,
        restored,
        missing_snapshots,
        created_files,
    })
}

/// 回滚点之后新建的文件清单（只提示不删除）：新建没有旧内容、进不了快照台账，
/// 用变更集（`change_sets`，kind=create）按时间锚点筛出来报告给用户。
fn created_files_since(
    store: &Store,
    session_id: &str,
    target_revision: i64,
) -> Result<Vec<String>> {
    let target = store
        .rewind_points(session_id)?
        .into_iter()
        .find(|p| p.revision == target_revision);
    let Some(target) = target else {
        return Ok(vec![]);
    };
    let Ok(at) = chrono::DateTime::parse_from_rfc3339(&target.created_at) else {
        return Ok(vec![]);
    };
    let since_ms = at.timestamp_millis();
    let mut out = vec![];
    for cs in store.list_change_sets(session_id, None, 500, None)? {
        if cs.kind == "create" && cs.created_at >= since_ms {
            out.push(cs.path);
        }
    }
    Ok(out)
}

/// 从新到旧还原快照（台账已按 revision 降序）：最早一条最后落地，
/// 落完才是覆盖前的原貌。快照文件缺失只记名跳过，不 fail 整轮回滚。
fn restore_snapshots(snapshots: &[FileSnapshotRow]) -> Result<(Vec<String>, Vec<String>)> {
    let mut restored = vec![];
    let mut missing = vec![];
    for s in snapshots {
        let src = Path::new(&s.snapshot_path);
        if !src.is_file() {
            missing.push(s.path.clone());
            continue;
        }
        let dest = Path::new(&s.path);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| anyhow!("创建目录 {} 失败：{e}", parent.display()))?;
        }
        std::fs::copy(src, dest).map_err(|e| anyhow!("还原文件 {} 失败：{e}", s.path))?;
        restored.push(s.path.clone());
    }
    Ok((restored, missing))
}

/// 边界清单文案（/rewind 无参数时）。
pub(crate) fn format_rewind_points(points: &[RewindPointView]) -> String {
    if points.is_empty() {
        return "本会话还没有可回滚的用户消息。".to_string();
    }
    let mut out = String::from(
        "可回滚边界（/rewind <编号> 回滚到该条用户消息发出之前的状态，该条一并删除）：\n",
    );
    for p in points {
        out.push_str(&format!(
            "  {}. revision {} —— {}\n",
            p.index, p.revision, p.preview
        ));
    }
    out.push_str("回滚将删除该条及之后的全部消息，并把被覆盖的文件还原为覆盖前内容；之后新建的文件不删除、仅提示。");
    out
}

/// 回滚报告文案（/rewind <编号> 执行后）。
pub(crate) fn format_rewind_report(report: &RewindReport) -> String {
    let mut out = format!(
        "已回滚到 revision {}：删除 {} 条消息。",
        report.target_revision, report.deleted_messages
    );
    if report.restored.is_empty() {
        out.push_str("\n没有需要还原的覆盖文件。");
    } else {
        out.push_str(&format!(
            "\n已还原 {} 个被覆盖的文件：\n",
            report.restored.len()
        ));
        for p in &report.restored {
            out.push_str(&format!("  {p}\n"));
        }
    }
    if !report.missing_snapshots.is_empty() {
        out.push_str(&format!(
            "\n{} 个快照文件缺失，已跳过（回收区可能被清理过）：\n",
            report.missing_snapshots.len()
        ));
        for p in &report.missing_snapshots {
            out.push_str(&format!("  {p}\n"));
        }
    }
    if !report.created_files.is_empty() {
        out.push_str("\n回滚点之后新建的文件不删除，如需清理请手动处理：\n");
        for p in &report.created_files {
            out.push_str(&format!("  {p}\n"));
        }
    }
    out
}

#[cfg(test)]
mod tests;
