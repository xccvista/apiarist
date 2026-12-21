//! Store：模型目录（v45 `model_catalog` / `model_catalog_changes`）读取与变更通知。
//!
//! 目录是内核里「当前有哪些模型」的唯一真相源：
//! - `model_catalog` 每个 `(endpoint_id, model)` 一条，`status = active | retired`；
//! - `model_catalog_changes` 只追加，`revision` 单调递增，是 `apiarist_models`
//!   `notices[]` 与 `catalogRevision` 的来源；
//! - 对账写入逻辑在同目录 `model_catalog_reconcile.rs`；
//! - 退役条目保留在目录里只用于「已下线」判定与审计，**不进入**对外模型清单。

use super::*;
use crate::catalog::{CatalogEntry, CatalogNotice};
use anyhow::Result;
use rusqlite::params;

pub(crate) const MIGRATION_V45: &str = r#"
CREATE TABLE IF NOT EXISTS model_catalog (
    endpoint_id   TEXT NOT NULL,
    model         TEXT NOT NULL,
    status        TEXT NOT NULL,
    meta_json     TEXT NOT NULL,
    profile_json  TEXT NOT NULL,
    first_seen    TEXT NOT NULL,
    last_seen     TEXT NOT NULL,
    retired_at    TEXT,
    PRIMARY KEY (endpoint_id, model)
);
CREATE TABLE IF NOT EXISTS model_catalog_changes (
    revision      INTEGER PRIMARY KEY AUTOINCREMENT,
    at            TEXT NOT NULL,
    kind          TEXT NOT NULL,
    endpoint_id   TEXT NOT NULL,
    model         TEXT NOT NULL,
    detail_json   TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_model_catalog_changes_endpoint
    ON model_catalog_changes(endpoint_id, revision);
"#;

pub(super) fn row_from_sql(r: &rusqlite::Row<'_>) -> rusqlite::Result<CatalogEntry> {
    let meta_json: String = r.get(3)?;
    let profile_json: String = r.get(4)?;
    Ok(CatalogEntry {
        endpoint_id: r.get(0)?,
        model: r.get(1)?,
        status: r.get(2)?,
        meta: serde_json::from_str(&meta_json).unwrap_or_default(),
        profile: serde_json::from_str(&profile_json).unwrap_or_default(),
        first_seen: r.get(5)?,
        last_seen: r.get(6)?,
        retired_at: r.get(7)?,
    })
}

fn notice_from_sql(r: &rusqlite::Row<'_>) -> rusqlite::Result<CatalogNotice> {
    let detail_json: String = r.get(4)?;
    let detail: serde_json::Value =
        serde_json::from_str(&detail_json).unwrap_or(serde_json::Value::Null);
    let replaced_by = detail
        .get("replacedBy")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str().map(str::to_string))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(CatalogNotice {
        revision: r.get(0)?,
        kind: r.get(1)?,
        endpoint_id: r.get(2)?,
        model: r.get(3)?,
        replaced_by,
    })
}

impl Store {
    /// 全量目录（含退役条目），按 `(endpoint_id, model)` 排序。
    pub fn catalog_entries(&self) -> Result<Vec<CatalogEntry>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT endpoint_id, model, status, meta_json, profile_json, first_seen, last_seen, retired_at
             FROM model_catalog ORDER BY endpoint_id ASC, model ASC",
        )?;
        let rows = stmt.query_map([], row_from_sql)?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// 单个端点下的目录条目（含退役）。
    pub fn catalog_entries_for(&self, endpoint_id: &str) -> Result<Vec<CatalogEntry>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let out = super::model_catalog_rows::load_entries(&tx, endpoint_id)?;
        tx.commit()?;
        Ok(out)
    }

    /// 当前目录修订号（最近一次变更的 revision；无变更 = 0）。
    pub fn catalog_revision(&self) -> Result<i64> {
        let conn = self.conn();
        let n: i64 = conn.query_row(
            "SELECT COALESCE(MAX(revision), 0) FROM model_catalog_changes",
            [],
            |r| r.get(0),
        )?;
        Ok(n)
    }

    /// 变更通知：`since = Some(r)` 返回 `revision > r` 的增量（升序）；
    /// `since = None` 返回最近 `limit` 条（按时间升序）。只含名称与替代指针。
    pub fn catalog_changes(&self, since: Option<i64>, limit: i64) -> Result<Vec<CatalogNotice>> {
        let limit = limit.clamp(1, 200);
        let conn = self.conn();
        let mut rows: Vec<CatalogNotice> = Vec::new();
        if let Some(r) = since {
            let mut stmt = conn.prepare(
                "SELECT revision, kind, endpoint_id, model, detail_json FROM model_catalog_changes
                 WHERE revision > ?1 ORDER BY revision ASC LIMIT ?2",
            )?;
            let mapped = stmt.query_map(params![r, limit], notice_from_sql)?;
            for row in mapped {
                rows.push(row?);
            }
        } else {
            let mut stmt = conn.prepare(
                "SELECT revision, kind, endpoint_id, model, detail_json FROM model_catalog_changes
                 ORDER BY revision DESC LIMIT ?1",
            )?;
            let mapped = stmt.query_map(params![limit], notice_from_sql)?;
            for row in mapped {
                rows.push(row?);
            }
            rows.reverse();
        }
        Ok(rows)
    }
}
