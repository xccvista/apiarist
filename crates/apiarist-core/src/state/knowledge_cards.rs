//! Store 领域方法：knowledge。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

impl Store {
    pub fn add_kn_card(
        &self,
        snapshot_id: &str,
        title: &str,
        body: &str,
        status: &str,
        provenance: Option<&serde_json::Value>,
    ) -> Result<KnCardRow> {
        anyhow::ensure!(
            matches!(status, "finalized" | "draft" | "conflict" | "unknown"),
            "知识卡状态取值：finalized | draft | conflict | unknown"
        );
        let id = uuid::Uuid::new_v4().to_string();
        {
            let conn = self.conn();
            let exists: Option<String> = conn
                .query_row(
                    "SELECT id FROM kn_snapshots WHERE id = ?1",
                    params![snapshot_id],
                    |r| r.get(0),
                )
                .optional()?;
            anyhow::ensure!(exists.is_some(), "快照不存在: {snapshot_id}");
            conn.execute(
                "INSERT INTO kn_cards(id, snapshot_id, title, body, status, provenance_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id, snapshot_id, title, body, status,
                    provenance.map(|v| v.to_string()), now_ms()
                ],
            )?;
        }
        let conn = self.conn();
        let row = conn.query_row(
            "SELECT id, snapshot_id, title, body, status, provenance_json, created_at
             FROM kn_cards WHERE id = ?1",
            params![id],
            |r| {
                let provenance: Option<String> = r.get(5)?;
                Ok(KnCardRow {
                    id: r.get(0)?,
                    snapshot_id: r.get(1)?,
                    title: r.get(2)?,
                    body: r.get(3)?,
                    status: r.get(4)?,
                    provenance: provenance.and_then(|s| serde_json::from_str(&s).ok()),
                    created_at: r.get(6)?,
                })
            },
        )?;
        Ok(row)
    }

    pub fn list_kn_cards(&self, snapshot_id: &str) -> Result<Vec<KnCardRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, snapshot_id, title, body, status, provenance_json, created_at
             FROM kn_cards WHERE snapshot_id = ?1 ORDER BY created_at ASC",
        )?;
        let rows = stmt
            .query_map(params![snapshot_id], |r| {
                let provenance: Option<String> = r.get(5)?;
                Ok(KnCardRow {
                    id: r.get(0)?,
                    snapshot_id: r.get(1)?,
                    title: r.get(2)?,
                    body: r.get(3)?,
                    status: r.get(4)?,
                    provenance: provenance.and_then(|s| serde_json::from_str(&s).ok()),
                    created_at: r.get(6)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn get_kn_card(&self, id: &str) -> Result<Option<KnCardRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT id, snapshot_id, title, body, status, provenance_json, created_at
                 FROM kn_cards WHERE id = ?1",
                params![id],
                kn_card_from_row,
            )
            .optional()?;
        Ok(row)
    }

    /// 项目 / 需求范围内的未决知识卡（`status != 'finalized'`）。
    ///
    /// 知识页与需求链路都用这一条查询，避免两处各算一套（FR-KN-15）。
    pub fn list_pending_kn_cards(
        &self,
        project_id: &str,
        spec_id: Option<&str>,
    ) -> Result<Vec<PendingKnCardRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT c.id, c.snapshot_id, s.spec_id, sp.name, s.project_id, s.seq,
                    s.status, c.title, c.body, c.status, c.provenance_json, c.created_at
             FROM kn_cards c
             JOIN kn_snapshots s ON s.id = c.snapshot_id
             JOIN specs sp ON sp.id = s.spec_id
             WHERE s.project_id = ?1 AND (?2 IS NULL OR s.spec_id = ?2)
               AND c.status != 'finalized'
             ORDER BY c.created_at ASC",
        )?;
        let rows = stmt
            .query_map(params![project_id, spec_id], |r| {
                let provenance: Option<String> = r.get(10)?;
                Ok(PendingKnCardRow {
                    id: r.get(0)?,
                    snapshot_id: r.get(1)?,
                    spec_id: r.get(2)?,
                    spec_name: r.get(3)?,
                    project_id: r.get(4)?,
                    seq: r.get(5)?,
                    snapshot_status: r.get(6)?,
                    title: r.get(7)?,
                    body: r.get(8)?,
                    status: r.get(9)?,
                    provenance: provenance.and_then(|s| serde_json::from_str(&s).ok()),
                    created_at: r.get(11)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 未决知识卡计数（项目 / 需求范围）；与 [`Self::list_pending_kn_cards`] 同口径。
    pub fn count_pending_kn_cards(&self, project_id: &str, spec_id: Option<&str>) -> Result<i64> {
        let conn = self.conn();
        let n = conn.query_row(
            "SELECT COUNT(*) FROM kn_cards c
             JOIN kn_snapshots s ON s.id = c.snapshot_id
             WHERE s.project_id = ?1 AND (?2 IS NULL OR s.spec_id = ?2)
               AND c.status != 'finalized'",
            params![project_id, spec_id],
            |r| r.get(0),
        )?;
        Ok(n)
    }

    /// 裁定知识卡：`finalized` 是吸收态；未决项可在三种非定稿状态间重分类。
    pub fn decide_kn_card(&self, id: &str, status: &str) -> Result<KnCardRow> {
        anyhow::ensure!(
            matches!(status, "finalized" | "draft" | "conflict" | "unknown"),
            "知识卡状态取值：finalized | draft | conflict | unknown"
        );
        let current = self
            .get_kn_card(id)?
            .with_context(|| format!("知识卡不存在: {id}"))?;
        anyhow::ensure!(current.status != "finalized", "知识卡已确认，不能再次裁定");
        anyhow::ensure!(
            current.status != status,
            "知识卡当前已是 {} 状态",
            current.status
        );
        {
            let conn = self.conn();
            let n = conn.execute(
                "UPDATE kn_cards SET status = ?2 WHERE id = ?1 AND status = ?3",
                params![id, status, current.status],
            )?;
            anyhow::ensure!(n > 0, "知识卡状态已被其他操作修改，请刷新后重试");
        }
        self.get_kn_card(id)?.context("知识卡裁定后读不回")
    }
}
