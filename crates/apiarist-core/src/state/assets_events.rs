//! Store 领域方法：assets。

use super::*;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};

impl Store {
    pub fn append_asset_event(
        &self,
        asset_id: &str,
        action: &str,
        detail: Option<&serde_json::Value>,
    ) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO asset_events(asset_id, action, detail_json, at) VALUES (?1, ?2, ?3, ?4)",
            params![asset_id, action, detail.map(|d| d.to_string()), now_ms()],
        )?;
        Ok(())
    }

    pub fn list_asset_events(&self, asset_id: &str, limit: i64) -> Result<Vec<AssetEventRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT seq, asset_id, action, detail_json, at FROM asset_events
             WHERE asset_id = ?1 ORDER BY seq DESC LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![asset_id, limit], |r| {
                let detail: Option<String> = r.get(3)?;
                Ok(AssetEventRow {
                    seq: r.get(0)?,
                    asset_id: r.get(1)?,
                    action: r.get(2)?,
                    detail: detail.and_then(|s| serde_json::from_str(&s).ok()),
                    at: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn asset_stats(&self, project_id: &str) -> Result<AssetStats> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT state, COUNT(*), COALESCE(SUM(size), 0) FROM assets
             WHERE project_id = ?1 GROUP BY state",
        )?;
        let mut stats = AssetStats {
            project_id: project_id.to_string(),
            total: 0,
            scratch: 0,
            artifact: 0,
            archived: 0,
            deleted: 0,
            tombstone: 0,
            active_bytes: 0,
            archived_bytes: 0,
            trash_bytes: 0,
        };
        let rows = stmt.query_map(params![project_id], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })?;
        for row in rows {
            let (state, count, bytes) = row?;
            stats.total += count;
            match state.as_str() {
                "scratch" => {
                    stats.scratch += count;
                    stats.active_bytes += bytes;
                }
                "artifact" => {
                    stats.artifact += count;
                    stats.active_bytes += bytes;
                }
                "archived" => {
                    stats.archived += count;
                    stats.archived_bytes += bytes;
                }
                "deleted" => {
                    stats.deleted += count;
                    stats.trash_bytes += bytes;
                }
                "tombstone" => {
                    stats.tombstone += count;
                    stats.archived_bytes += bytes;
                }
                _ => {}
            }
        }
        Ok(stats)
    }

    /// 该资产最近一条未恢复的回收区记录：(id, stored_path, original_path)。
    pub fn latest_trash_for_asset(
        &self,
        asset_id: &str,
    ) -> Result<Option<(String, String, String)>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT id, stored_path, original_path FROM trash_items
                 WHERE asset_id = ?1 AND restored_at IS NULL
                 ORDER BY deleted_at DESC LIMIT 1",
                params![asset_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        Ok(row)
    }
}
