//! Store 领域方法：knowledge。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

impl Store {
    /// 保存源文档工作副本：只标 `dirty=1`，不改任何快照（FR-KN-13）。
    pub fn update_kn_source(&self, id: &str, body: &str) -> Result<KnSourceRow> {
        let hash = sha256_hex(body.as_bytes());
        {
            let conn = self.conn();
            let n = conn.execute(
                "UPDATE kn_sources SET body = ?2, content_hash = ?3, dirty = 1, updated_at = ?4
                 WHERE id = ?1",
                params![id, body, hash, now_ms()],
            )?;
            anyhow::ensure!(n > 0, "源文档不存在: {id}");
        }
        self.get_kn_source(id)?.context("源文档保存后读不回")
    }

    pub fn get_kn_source(&self, id: &str) -> Result<Option<KnSourceRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT id, project_id, spec_id, name, path, body, content_hash, dirty,
                        created_at, updated_at
                 FROM kn_sources WHERE id = ?1",
                params![id],
                kn_source_from_row,
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_kn_sources(&self, spec_id: &str) -> Result<Vec<KnSourceRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, project_id, spec_id, name, path, body, content_hash, dirty,
                    created_at, updated_at
             FROM kn_sources WHERE spec_id = ?1 ORDER BY name ASC",
        )?;
        let rows = stmt
            .query_map(params![spec_id], kn_source_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 锁定派生 / 重新派生。
    ///
    /// - 同一需求已有 `locked` 且未要求 `regenerate` → 拒绝（FR-KN-08）；
    /// - `regenerate` 先把旧 locked 标 `superseded`，再生成 `seq + 1`；
    /// - 源文档只清 `dirty`，内容不改（FR-KN-11）。
    pub fn lock_knowledge_snapshot(
        &self,
        project_id: &str,
        spec_id: &str,
        author: &str,
        note: Option<&str>,
        regenerate: bool,
    ) -> Result<KnSnapshotRow> {
        let mut conn = self.conn();
        let now = now_ms();
        let snapshot_id = uuid::Uuid::new_v4().to_string();
        {
            let tx = conn.transaction()?;
            let spec_project: Option<String> = tx
                .query_row(
                    "SELECT project_id FROM specs WHERE id = ?1",
                    params![spec_id],
                    |r| r.get(0),
                )
                .optional()?;
            let spec_project =
                spec_project.ok_or_else(|| anyhow::anyhow!("需求不存在: {spec_id}"))?;
            anyhow::ensure!(spec_project == project_id, "需求不属于该项目");

            let mut stmt = tx.prepare(
                "SELECT id, name, path, content_hash, body FROM kn_sources
                 WHERE spec_id = ?1 ORDER BY name ASC",
            )?;
            let sources = stmt
                .query_map(params![spec_id], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                    ))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            drop(stmt);
            anyhow::ensure!(!sources.is_empty(), "没有源文档，无法锁定派生");

            let locked: Option<(String, i64)> = tx
                .query_row(
                    "SELECT id, seq FROM kn_snapshots WHERE spec_id = ?1 AND status = 'locked'",
                    params![spec_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            if let Some((_, old_seq)) = &locked {
                anyhow::ensure!(
                    regenerate,
                    "已有生效中的快照（seq {old_seq}）· 请先重新派生或撤销锁定"
                );
            }

            let seq: i64 = tx.query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM kn_snapshots WHERE spec_id = ?1",
                params![spec_id],
                |r| r.get(0),
            )?;
            if let Some((old_id, _)) = &locked {
                tx.execute(
                    "UPDATE kn_snapshots
                     SET status = 'superseded',
                         note = CASE WHEN note IS NULL OR note = '' THEN ?2
                                     ELSE note || ' · ' || ?2 END,
                         updated_at = ?3
                     WHERE id = ?1",
                    params![old_id, format!("被 seq {seq} 替代"), now],
                )?;
            }

            let mut combined = String::new();
            for (_, name, _, hash, _) in &sources {
                combined.push_str(name);
                combined.push(':');
                combined.push_str(hash);
                combined.push('\n');
            }
            let content_hash = sha256_hex(combined.as_bytes());

            tx.execute(
                "INSERT INTO kn_snapshots(id, project_id, spec_id, seq, status, content_hash,
                    doc_count, claims_json, author, note, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, 'locked', ?5, ?6, '{}', ?7, ?8, ?9, ?9)",
                params![
                    snapshot_id,
                    project_id,
                    spec_id,
                    seq,
                    content_hash,
                    sources.len() as i64,
                    author,
                    note,
                    now
                ],
            )?;
            for (source_id, name, path, hash, body) in &sources {
                tx.execute(
                    "INSERT INTO kn_snapshot_docs(snapshot_id, source_id, name, path, content_hash, body)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![snapshot_id, source_id, name, path, hash, body],
                )?;
            }
            tx.execute(
                "UPDATE kn_sources SET dirty = 0, updated_at = ?2 WHERE spec_id = ?1",
                params![spec_id, now],
            )?;
            tx.commit()?;
        }
        drop(conn);
        self.get_kn_snapshot(&snapshot_id)?
            .context("快照写入后读不回")
    }

    /// 撤销锁定：只把 locked 标 revoked，不删快照、不删源文档、不撤审计。
    pub fn revoke_kn_snapshot(&self, id: &str, note: Option<&str>) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE kn_snapshots SET status = 'revoked', note = COALESCE(?2, note), updated_at = ?3
             WHERE id = ?1 AND status = 'locked'",
            params![id, note, now_ms()],
        )?;
        Ok(n > 0)
    }

    pub fn get_kn_snapshot(&self, id: &str) -> Result<Option<KnSnapshotRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                &format!("SELECT {SNAPSHOT_COLUMNS} FROM kn_snapshots s WHERE s.id = ?1"),
                params![id],
                kn_snapshot_from_row,
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_kn_snapshots(
        &self,
        project_id: &str,
        spec_id: Option<&str>,
    ) -> Result<Vec<KnSnapshotRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {SNAPSHOT_COLUMNS} FROM kn_snapshots s
             WHERE s.project_id = ?1 AND (?2 IS NULL OR s.spec_id = ?2)
             ORDER BY s.created_at DESC"
        ))?;
        let rows = stmt
            .query_map(params![project_id, spec_id], kn_snapshot_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn list_kn_snapshot_docs(&self, snapshot_id: &str) -> Result<Vec<KnSnapshotDocRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT source_id, name, path, content_hash, body FROM kn_snapshot_docs
             WHERE snapshot_id = ?1 ORDER BY name ASC",
        )?;
        let rows = stmt
            .query_map(params![snapshot_id], |r| {
                Ok(KnSnapshotDocRow {
                    source_id: r.get(0)?,
                    name: r.get(1)?,
                    path: r.get(2)?,
                    content_hash: r.get(3)?,
                    body: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
