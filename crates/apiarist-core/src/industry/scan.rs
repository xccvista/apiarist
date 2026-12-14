//! industry：scan。

use anyhow::Result;
use serde_json::{json, Value};

use crate::audit::{self, AuditEvent};
use crate::state::Store;
use serde::Serialize;

use super::*;

#[derive(Debug, Clone, Serialize)]
pub struct ScanEntry {
    pub path: String,
    pub id: Option<String>,
    pub name: Option<String>,
    /// new | draft | unchanged | invalid
    pub outcome: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanReport {
    pub dir: String,
    pub files: usize,
    pub packs: usize,
    pub new_count: usize,
    pub draft_count: usize,
    pub unchanged_count: usize,
    pub invalid_count: usize,
    /// 读取或 JSON 解析失败的文件（不阻塞其它文件）。
    pub errors: Vec<String>,
    pub items: Vec<ScanEntry>,
}

/// 目录扫描结果：包原文（文件名, JSON）、文件总数、读取失败列表。
type CollectedPacks = (Vec<(String, Value)>, usize, Vec<String>);

pub(crate) fn collect_pack_values(dir: &str) -> Result<CollectedPacks> {
    let root = std::path::Path::new(dir);
    anyhow::ensure!(root.is_dir(), "目录不存在或不是目录: {dir}");
    let mut paths: Vec<std::path::PathBuf> = std::fs::read_dir(root)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.eq_ignore_ascii_case("json"))
        })
        .collect();
    paths.sort();
    let files = paths.len();
    let mut values = Vec::new();
    let mut errors = Vec::new();
    for path in paths {
        match read_pack_file(&path) {
            Ok(items) => {
                let name = path.display().to_string();
                values.extend(items.into_iter().map(|v| (name.clone(), v)));
            }
            Err(e) => errors.push(format!("{}: {e}", path.display())),
        }
    }
    Ok((values, files, errors))
}

pub(crate) fn read_pack_file(path: &std::path::Path) -> std::result::Result<Vec<Value>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("读取失败: {e}"))?;
    let value: Value = serde_json::from_str(&text).map_err(|e| format!("JSON 解析失败: {e}"))?;
    match value {
        Value::Array(items) => Ok(items),
        Value::Object(_) => Ok(vec![value]),
        _ => Err("内容既不是包对象也不是数组".into()),
    }
}

pub(crate) fn build_scan_report(
    store: &Store,
    dir: &str,
    values: &[(String, Value)],
    files: usize,
    errors: Vec<String>,
) -> Result<ScanReport> {
    let mut items = Vec::new();
    for (path, value) in values {
        let preview = preview_import(store, std::slice::from_ref(value))?;
        for item in preview.items {
            items.push(ScanEntry {
                path: path.clone(),
                id: item.id,
                name: item.name,
                outcome: item.outcome,
                reason: item.reason,
            });
        }
    }
    let count = |outcome: &str| items.iter().filter(|i| i.outcome == outcome).count();
    Ok(ScanReport {
        dir: dir.to_string(),
        files,
        packs: values.len(),
        new_count: count("new"),
        draft_count: count("draft"),
        unchanged_count: count("unchanged"),
        invalid_count: count("invalid"),
        errors,
        items,
    })
}

/// 扫描目录下的 `*.json`（对象或数组），逐包预览导入结论；不写库。
pub fn scan_dir(store: &Store, dir: &str) -> Result<ScanReport> {
    let (values, files, errors) = collect_pack_values(dir)?;
    build_scan_report(store, dir, &values, files, errors)
}

/// 扫描并确认导入：新增 rev1 或合并为草稿，写审计。
pub fn scan_import(store: &Store, dir: &str, author: &str) -> Result<(ScanReport, ImportSummary)> {
    let (values, files, errors) = collect_pack_values(dir)?;
    let report = build_scan_report(store, dir, &values, files, errors)?;
    let packs: Vec<Value> = values.into_iter().map(|(_, v)| v).collect();
    let summary = apply_import(store, &packs, author)?;
    let mut ev = AuditEvent::new(None, "industry.pack.scan_import");
    ev.detail = Some(json!({
        "dir": dir,
        "files": report.files,
        "packs": report.packs,
        "added": summary.added,
        "drafted": summary.drafted,
        "invalid": summary.invalid,
        "author": author,
    }));
    audit::record(store, ev);
    Ok((report, summary))
}

/// 导出所有未删除包的当前正式修订（草稿天然不在这里）。
pub fn export(store: &Store) -> Result<Vec<Value>> {
    let mut out = Vec::new();
    for pack in store.list_industry_packs(false)? {
        if let Some(revision) = store.get_pack_revision(&pack.id, pack.rev)? {
            out.push(revision.data);
        }
    }
    Ok(out)
}

/// 导入合并：以正式修订为底，覆盖导入涉及的顶层字段；保留 id。
pub(crate) fn merge_import(base: &Value, imported: &Value) -> Value {
    let mut merged = base.as_object().cloned().unwrap_or_default();
    if let Some(obj) = imported.as_object() {
        for (key, value) in obj {
            merged.insert(key.clone(), value.clone());
        }
    }
    if let Some(id) = imported.get("id").cloned() {
        merged.insert("id".into(), id);
    }
    Value::Object(merged)
}

pub(crate) fn valid_slug(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// `^[0-9]+(\.[0-9]+){0,3}([-+][\w.-]+)?$`
pub(crate) fn valid_version(version: &str) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or("");
    let parts: Vec<&str> = core.split('.').collect();
    if parts.is_empty() || parts.len() > 4 {
        return false;
    }
    if !parts
        .iter()
        .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
    {
        return false;
    }
    if let Some(idx) = version.find(['-', '+']) {
        let suffix = &version[idx + 1..];
        !suffix.is_empty()
            && suffix
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-')
    } else {
        true
    }
}
