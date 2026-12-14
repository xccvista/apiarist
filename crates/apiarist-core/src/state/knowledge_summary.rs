//! Store 领域方法：knowledge。

use super::*;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};

impl Store {
    /// 知识页概览：账本水位取项目内最大 seq（FR-KN-02）。
    pub fn knowledge_summary(&self, project_id: &str) -> Result<KnowledgeSummary> {
        let conn = self.conn();
        let specs = {
            let mut stmt = conn.prepare(
                "SELECT id, project_id, name, status, created_at FROM specs
                 WHERE project_id = ?1 ORDER BY created_at ASC",
            )?;
            let rows = stmt
                .query_map(params![project_id], spec_from_row)?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        let mut summary = KnowledgeSummary {
            project_id: project_id.to_string(),
            max_seq: 0,
            source_count: 0,
            dirty_count: 0,
            locked_count: 0,
            revoked_count: 0,
            pending_count: 0,
            specs: Vec::new(),
        };
        for spec in specs {
            let source_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM kn_sources WHERE spec_id = ?1",
                params![spec.id],
                |r| r.get(0),
            )?;
            let dirty_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM kn_sources WHERE spec_id = ?1 AND dirty = 1",
                params![spec.id],
                |r| r.get(0),
            )?;
            let locked_seq: Option<i64> = conn
                .query_row(
                    "SELECT seq FROM kn_snapshots WHERE spec_id = ?1 AND status = 'locked'",
                    params![spec.id],
                    |r| r.get(0),
                )
                .optional()?;
            let max_seq: Option<i64> = conn
                .query_row(
                    "SELECT MAX(seq) FROM kn_snapshots WHERE spec_id = ?1",
                    params![spec.id],
                    |r| r.get(0),
                )
                .optional()?
                .flatten();
            let revoked_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM kn_snapshots WHERE spec_id = ?1 AND status = 'revoked'",
                params![spec.id],
                |r| r.get(0),
            )?;
            let card_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM kn_cards c JOIN kn_snapshots s ON s.id = c.snapshot_id
                 WHERE s.spec_id = ?1",
                params![spec.id],
                |r| r.get(0),
            )?;
            let pending_count: i64 = conn.query_row(
                "SELECT COUNT(*) FROM kn_cards c JOIN kn_snapshots s ON s.id = c.snapshot_id
                 WHERE s.spec_id = ?1 AND c.status != 'finalized'",
                params![spec.id],
                |r| r.get(0),
            )?;

            summary.source_count += source_count;
            summary.dirty_count += dirty_count;
            summary.revoked_count += revoked_count;
            summary.pending_count += pending_count;
            summary.max_seq = summary.max_seq.max(max_seq.unwrap_or(0));
            if locked_seq.is_some() {
                summary.locked_count += 1;
            }
            summary.specs.push(KnowledgeSpecSummary {
                id: spec.id,
                name: spec.name,
                status: spec.status,
                created_at: spec.created_at,
                source_count,
                dirty_count,
                locked_seq,
                revoked_count,
                card_count,
                pending_count,
            });
        }
        Ok(summary)
    }

    // ---------- 编排：定时作业（需求 §10.8）----------
}
