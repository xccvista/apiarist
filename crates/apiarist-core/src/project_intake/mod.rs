//! 已有项目资料的待复核保留与首次发布。预览不落库，确认时才写来源摘要。
mod confirm;
#[cfg(test)]
mod tests;

use crate::project_preview::Preview;
use crate::state::{ProjectHistoryRow, Store};
use anyhow::{ensure, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub commit: String,
    pub subject: String,
    pub digest: String,
    pub retained_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub release: String,
    pub spec: String,
    pub changed: bool,
    pub previous: Option<String>,
}

pub struct Confirm<'a> {
    pub key: &'a str,
    pub files: &'a [usize],
    pub history: &'a [usize],
}

/// 仅选历史：只写待复核记录，不创建当前版。
pub fn retain_history(
    store: &Store,
    project: &str,
    preview: &Preview,
    selected: &[usize],
    allowed: impl Fn(&Path, &str) -> bool,
) -> Result<Vec<HistoryEntry>> {
    if selected.is_empty() {
        return Ok(Vec::new());
    }
    let history = preview.verify_history(selected, allowed)?;
    let items: Vec<_> = history
        .into_iter()
        .map(|item| (item.commit, item.subject))
        .collect();
    let rows = store.retain_project_history(project, &items)?;
    Ok(rows.into_iter().map(entry).collect())
}

pub fn pending_history(store: &Store, project: &str) -> Result<Vec<HistoryEntry>> {
    Ok(store
        .list_project_history(project)?
        .into_iter()
        .map(entry)
        .collect())
}

/// 撤回结果：`ids` 只含本次真正移出待复核的记录（重复撤回不计入）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retracted {
    pub ids: Vec<String>,
    pub pending: Vec<HistoryEntry>,
}

/// 撤回待复核历史：只标记撤回，不删除记录；返回本次移出的编号与撤回后仍在待复核的列表。
/// 重复撤回同一记录幂等，空清单或重复编号拒绝。
pub fn retract_history(store: &Store, project: &str, ids: &[String]) -> Result<Retracted> {
    ensure!(!ids.is_empty(), "请选择要撤回的待复核历史");
    let mut seen = std::collections::HashSet::new();
    for id in ids {
        ensure!(!id.trim().is_empty(), "待复核记录编号无效");
        ensure!(seen.insert(id.as_str()), "重复的待复核记录编号");
    }
    let ids = store.retract_project_history(project, ids)?;
    Ok(Retracted {
        ids,
        pending: pending_history(store, project)?,
    })
}

fn entry(row: ProjectHistoryRow) -> HistoryEntry {
    HistoryEntry {
        id: row.id,
        commit: row.commit,
        subject: row.subject,
        digest: row.digest,
        retained_at: row.retained_at,
    }
}

/// 确认当前资料并发布；快速与完整入口都调用此函数。
pub fn confirm(
    store: &Store,
    project: &str,
    preview: &Preview,
    choice: Confirm<'_>,
    allowed: impl Fn(&Path, &str) -> bool,
) -> Result<Published> {
    ensure!(!choice.key.trim().is_empty(), "需要操作标识");
    ensure!(!choice.files.is_empty(), "请选择要保存的当前资料");
    confirm::run(store, project, preview, choice, allowed)
}
