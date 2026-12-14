//! industry：import_export。

use anyhow::Result;
use serde_json::{json, Value};

use crate::audit::{self, AuditEvent};
use crate::state::Store;
use serde::Serialize;

use super::*;

/// 取归一化后条目的 `id`。
///
/// 调用点都先过了 `validate`，`id` 必然存在；但校验与归一化是两段独立逻辑，
/// 一旦将来不同步，这里返回错误（带上下文）比 panic 更容易定位，
/// 也不会让一条坏数据带崩整批导入。
fn required_id(value: &Value) -> Result<String> {
    value
        .get("id")
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .ok_or_else(|| anyhow::anyhow!("条目缺少 id 字段（校验与归一化不一致）"))
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportItem {
    pub id: Option<String>,
    pub name: Option<String>,
    /// new | draft | invalid | unchanged
    pub outcome: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportReport {
    pub total: usize,
    pub new_count: usize,
    pub draft_count: usize,
    pub invalid_count: usize,
    pub unchanged_count: usize,
    pub items: Vec<ImportItem>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportSummary {
    pub added: usize,
    pub drafted: usize,
    pub unchanged: usize,
    pub invalid: usize,
}

/// 逐项校验并判定导入结论（不写库）。
pub fn preview_import(store: &Store, values: &[Value]) -> Result<ImportReport> {
    let mut items = Vec::new();
    let (mut new_count, mut draft_count, mut invalid_count, mut unchanged_count) = (0, 0, 0, 0);
    for value in values {
        let id = value.get("id").and_then(|v| v.as_str()).map(str::to_string);
        let name = value
            .get("name")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let errors = validate(value);
        if !errors.is_empty() {
            invalid_count += 1;
            items.push(ImportItem {
                id,
                name,
                outcome: "invalid".into(),
                reason: Some(errors.join("；")),
            });
            continue;
        }
        let normalized = normalize(value)?;
        let id = required_id(&normalized)?;
        let existing = store.get_industry_pack(&id)?;
        let outcome = match existing {
            None => {
                new_count += 1;
                "new"
            }
            Some(pack) if pack.deleted => {
                invalid_count += 1;
                items.push(ImportItem {
                    id: Some(id),
                    name,
                    outcome: "invalid".into(),
                    reason: Some("包已软删除，请先恢复后再导入".into()),
                });
                continue;
            }
            Some(pack) => {
                let base = store
                    .get_pack_revision(&pack.id, pack.rev)?
                    .map(|r| r.data)
                    .unwrap_or(Value::Null);
                let merged = merge_import(&base, &normalized);
                if merged == base {
                    unchanged_count += 1;
                    "unchanged"
                } else {
                    draft_count += 1;
                    "draft"
                }
            }
        };
        items.push(ImportItem {
            id: Some(id),
            name,
            outcome: outcome.into(),
            reason: None,
        });
    }
    Ok(ImportReport {
        total: values.len(),
        new_count,
        draft_count,
        invalid_count,
        unchanged_count,
        items,
    })
}

/// 确认导入：新增 rev1；已存在则合并生成草稿；无法解析或全部无效时不写入。
pub fn apply_import(store: &Store, values: &[Value], author: &str) -> Result<ImportSummary> {
    let report = preview_import(store, values)?;
    anyhow::ensure!(
        report.new_count + report.draft_count > 0,
        "没有可导入的内容（新增 0 · 草稿 0）"
    );
    let mut summary = ImportSummary {
        added: 0,
        drafted: 0,
        unchanged: report.unchanged_count,
        invalid: report.invalid_count,
    };
    for value in values {
        if !validate(value).is_empty() {
            continue;
        }
        let normalized = normalize(value)?;
        let id = required_id(&normalized)?;
        match store.get_industry_pack(&id)? {
            None => {
                let digest = digest(&normalized);
                store.insert_industry_pack(&normalized, &digest, author, Some("导入"))?;
                summary.added += 1;
            }
            Some(pack) if pack.deleted => {}
            Some(pack) => {
                let base = store
                    .get_pack_revision(&pack.id, pack.rev)?
                    .map(|r| r.data)
                    .unwrap_or(Value::Null);
                let merged = merge_import(&base, &normalized);
                if merged == base {
                    continue;
                }
                let changes = diff(&base, &merged);
                let digest = digest(&merged);
                store.upsert_pack_draft(
                    &pack.id,
                    &merged,
                    &digest,
                    &changes,
                    author,
                    Some("导入"),
                )?;
                summary.drafted += 1;
            }
        }
    }
    let mut ev = AuditEvent::new(None, "industry.pack.import");
    ev.detail = Some(json!({
        "added": summary.added,
        "drafted": summary.drafted,
        "unchanged": summary.unchanged,
        "invalid": summary.invalid,
        "schema_checked": true,
        "author": author,
    }));
    audit::record(store, ev);
    Ok(summary)
}
