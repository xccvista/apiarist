//! Store：模型目录行的 SQL 读写辅助（供 model_catalog / model_catalog_reconcile 使用）。

use super::model_catalog::row_from_sql;
use crate::catalog::{CatalogEntry, CatalogProfile, ModelMeta, STATUS_ACTIVE};
use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use std::collections::HashMap;
pub(super) fn load_entries(
    tx: &rusqlite::Transaction<'_>,
    endpoint_id: &str,
) -> Result<Vec<CatalogEntry>> {
    let mut stmt = tx.prepare(
        "SELECT endpoint_id, model, status, meta_json, profile_json, first_seen, last_seen, retired_at
         FROM model_catalog WHERE endpoint_id = ?1 ORDER BY model ASC",
    )?;
    let rows = stmt.query_map(params![endpoint_id], row_from_sql)?;
    Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
}

pub(super) fn insert_row(tx: &rusqlite::Transaction<'_>, row: &CatalogEntry) -> Result<()> {
    tx.execute(
        "INSERT INTO model_catalog(endpoint_id, model, status, meta_json, profile_json, first_seen, last_seen, retired_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            row.endpoint_id,
            row.model,
            row.status,
            serde_json::to_string(&row.meta)?,
            serde_json::to_string(&row.profile)?,
            row.first_seen,
            row.last_seen,
            row.retired_at,
        ],
    )?;
    Ok(())
}

pub(super) fn update_row(tx: &rusqlite::Transaction<'_>, row: &CatalogEntry) -> Result<()> {
    tx.execute(
        "UPDATE model_catalog SET status = ?1, meta_json = ?2, profile_json = ?3,
           last_seen = ?4, retired_at = ?5 WHERE endpoint_id = ?6 AND model = ?7",
        params![
            row.status,
            serde_json::to_string(&row.meta)?,
            serde_json::to_string(&row.profile)?,
            row.last_seen,
            row.retired_at,
            row.endpoint_id,
            row.model,
        ],
    )?;
    Ok(())
}

pub(super) fn insert_change(
    tx: &rusqlite::Transaction<'_>,
    kind: &str,
    endpoint_id: &str,
    model: &str,
    detail: &serde_json::Value,
) -> Result<()> {
    tx.execute(
        "INSERT INTO model_catalog_changes(at, kind, endpoint_id, model, detail_json)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            Utc::now().to_rfc3339(),
            kind,
            endpoint_id,
            model,
            serde_json::to_string(detail)?,
        ],
    )?;
    Ok(())
}

pub(super) fn changed_profile(
    profiles: &HashMap<String, CatalogProfile>,
    model: &str,
    fallback: CatalogProfile,
) -> CatalogProfile {
    profiles.get(model).cloned().unwrap_or(fallback)
}

/// 旧库兼容：目录为空时把端点行里的静态清单当作 active 导入。
pub(super) fn import_legacy_models(
    tx: &rusqlite::Transaction<'_>,
    endpoint_id: &str,
    now: &str,
) -> Result<()> {
    let legacy_json: Option<String> = tx
        .query_row(
            "SELECT models_json FROM model_endpoints WHERE id = ?1",
            params![endpoint_id],
            |r| r.get(0),
        )
        .optional()?;
    let legacy_ids: Vec<String> = legacy_json
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    for model in legacy_ids {
        let model = model.trim();
        if model.is_empty() {
            continue;
        }
        insert_row(
            tx,
            &CatalogEntry {
                endpoint_id: endpoint_id.to_string(),
                model: model.to_string(),
                status: STATUS_ACTIVE.to_string(),
                meta: ModelMeta::default(),
                profile: CatalogProfile::default(),
                first_seen: now.to_string(),
                last_seen: now.to_string(),
                retired_at: None,
            },
        )?;
    }
    Ok(())
}

/// 把该端点的 active 模型名写回 `model_endpoints.models_json`（GUI/旧调用方仍读这里）。
pub(super) fn sync_endpoint_models(
    tx: &rusqlite::Transaction<'_>,
    endpoint_id: &str,
    from_discovery: bool,
    active_order: &[String],
) -> Result<()> {
    let next_models: Vec<String> = if from_discovery {
        active_order.to_vec()
    } else {
        let mut stmt = tx.prepare(
            "SELECT model FROM model_catalog WHERE endpoint_id = ?1 AND status = ?2 ORDER BY rowid ASC",
        )?;
        let rows = stmt.query_map(params![endpoint_id, STATUS_ACTIVE], |r| {
            r.get::<_, String>(0)
        })?;
        rows.collect::<rusqlite::Result<Vec<_>>>()?
    };
    let next_json = serde_json::to_string(&next_models)?;
    let current: Option<String> = tx
        .query_row(
            "SELECT models_json FROM model_endpoints WHERE id = ?1",
            params![endpoint_id],
            |r| r.get(0),
        )
        .optional()?;
    if current.is_some() && current.as_deref() != Some(next_json.as_str()) {
        tx.execute(
            "UPDATE model_endpoints SET models_json = ?1 WHERE id = ?2",
            params![next_json, endpoint_id],
        )?;
    }
    Ok(())
}
