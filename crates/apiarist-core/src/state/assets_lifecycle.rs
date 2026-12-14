//! Store 领域方法：assets。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

impl Store {
    pub fn create_asset(&self, asset: AssetInput<'_>) -> Result<AssetRow> {
        let AssetInput {
            project_id,
            session_id,
            name,
            path,
            kind,
            purpose,
            state,
            size,
            content_hash,
            origin,
        } = asset;

        anyhow::ensure!(
            matches!(state, "scratch" | "artifact"),
            "新资产只能是 scratch 或 artifact"
        );
        let id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO assets(id, project_id, session_id, name, path, kind, state, purpose,
                    size, content_hash, ref_count, origin, restorable, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 0, ?11, 1, ?12, ?12)",
                params![
                    id,
                    project_id,
                    session_id,
                    name,
                    path,
                    kind,
                    state,
                    purpose,
                    size,
                    content_hash,
                    origin,
                    now
                ],
            )?;
        }
        self.get_asset(&id)?.context("资产写入后读不回")
    }

    pub fn get_asset(&self, id: &str) -> Result<Option<AssetRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                &format!("SELECT {ASSET_COLUMNS} FROM assets WHERE id = ?1"),
                params![id],
                asset_from_row,
            )
            .optional()?;
        Ok(row)
    }

    /// 文本资产编辑后回写文件派生字段：只更新大小/hash/时间，不改状态与归属。
    pub fn update_asset_content(&self, id: &str, size: i64, content_hash: &str) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE assets SET size = ?2, content_hash = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, size, content_hash, now_ms()],
        )?;
        Ok(n > 0)
    }

    pub fn find_asset_by_path(&self, project_id: &str, path: &str) -> Result<Option<AssetRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                &format!(
                    "SELECT {ASSET_COLUMNS} FROM assets
                     WHERE project_id = ?1 AND path = ?2 AND state != 'deleted' LIMIT 1"
                ),
                params![project_id, path],
                asset_from_row,
            )
            .optional()?;
        Ok(row)
    }

    /// 按项目列资产；`state` / `kind` / `session_id` / `query` 可叠加（FR-ASSET-03）。
    pub fn list_assets(
        &self,
        project_id: &str,
        state: Option<&str>,
        kind: Option<&str>,
        session_id: Option<&str>,
        query: Option<&str>,
    ) -> Result<Vec<AssetRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ASSET_COLUMNS} FROM assets
             WHERE project_id = ?1
               AND (?2 IS NULL OR state = ?2)
               AND (?3 IS NULL OR kind = ?3)
               AND (?4 IS NULL OR session_id = ?4)
               AND (?5 IS NULL OR name LIKE '%' || ?5 || '%'
                    OR path LIKE '%' || ?5 || '%'
                    OR IFNULL(purpose, '') LIKE '%' || ?5 || '%')
             ORDER BY created_at DESC, id DESC"
        ))?;
        let rows = stmt
            .query_map(
                params![project_id, state, kind, session_id, query],
                asset_from_row,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// scratch → artifact（显式保留）。
    pub fn preserve_asset(&self, id: &str) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE assets SET state = 'artifact', updated_at = ?2 WHERE id = ?1 AND state = 'scratch'",
            params![id, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// scratch / artifact → archived（手动冷归档）。
    pub fn archive_asset(&self, id: &str) -> Result<bool> {
        let conn = self.conn();
        let now = now_ms();
        let n = conn.execute(
            "UPDATE assets SET state = 'archived', archived_at = ?2, updated_at = ?2
             WHERE id = ?1 AND state IN ('scratch','artifact')",
            params![id, now],
        )?;
        Ok(n > 0)
    }

    /// 软删除：只改账本状态；文件移动由 `assets::delete` 完成。
    pub fn mark_asset_deleted(&self, id: &str, purge_at: i64) -> Result<bool> {
        let conn = self.conn();
        let now = now_ms();
        let n = conn.execute(
            "UPDATE assets SET state = 'deleted', deleted_at = ?2, purge_at = ?3, updated_at = ?2
             WHERE id = ?1 AND state IN ('scratch','artifact','archived')",
            params![id, now, purge_at],
        )?;
        Ok(n > 0)
    }

    /// 恢复为活跃 / 冷归档（`to` = scratch | archived）。
    pub fn mark_asset_restored(&self, id: &str, to: &str) -> Result<bool> {
        anyhow::ensure!(
            matches!(to, "scratch" | "archived"),
            "恢复目标只能是 scratch 或 archived"
        );
        let conn = self.conn();
        let now = now_ms();
        let n = conn.execute(
            "UPDATE assets SET state = ?2, restorable = 1, deleted_at = NULL, purge_at = NULL,
                    archived_at = CASE WHEN ?2 = 'archived' THEN ?3 ELSE NULL END, updated_at = ?3
             WHERE id = ?1 AND state IN ('archived','deleted','tombstone')",
            params![id, to, now],
        )?;
        Ok(n > 0)
    }

    /// deleted（超期 + 零引用）→ tombstone（L2，元数据保留）。
    pub fn mark_asset_tombstone(&self, id: &str, purge_at: i64) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE assets SET state = 'tombstone', purge_at = ?2, updated_at = ?3
             WHERE id = ?1 AND state = 'deleted' AND ref_count = 0",
            params![id, purge_at, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// L3 物理清除后的账本标记：保留行作证据，`restorable = 0`。
    pub fn mark_asset_cleared(&self, id: &str) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE assets SET restorable = 0, purge_at = NULL, updated_at = ?2
             WHERE id = ?1 AND state = 'tombstone' AND restorable = 1 AND ref_count = 0",
            params![id, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// 登记引用信号；重复引用不重复计数。被引用的 scratch 自动升级 artifact。
    pub fn add_asset_ref(
        &self,
        asset_id: &str,
        kind: &str,
        ref_id: &str,
        note: Option<&str>,
    ) -> Result<bool> {
        let mut conn = self.conn();
        let exists: Option<String> = conn
            .query_row(
                "SELECT id FROM assets WHERE id = ?1",
                params![asset_id],
                |r| r.get(0),
            )
            .optional()?;
        anyhow::ensure!(exists.is_some(), "资产不存在: {asset_id}");
        let tx = conn.transaction()?;
        let n = tx.execute(
            "INSERT OR IGNORE INTO asset_refs(id, asset_id, kind, ref_id, note, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                uuid::Uuid::new_v4().to_string(),
                asset_id,
                kind,
                ref_id,
                note,
                now_ms()
            ],
        )?;
        if n > 0 {
            tx.execute(
                "UPDATE assets SET ref_count = ref_count + 1,
                        state = CASE WHEN state = 'scratch' THEN 'artifact' ELSE state END,
                        updated_at = ?2
                 WHERE id = ?1",
                params![asset_id, now_ms()],
            )?;
        }
        tx.commit()?;
        Ok(n > 0)
    }

    pub fn list_asset_refs(&self, asset_id: &str) -> Result<Vec<AssetRefRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, asset_id, kind, ref_id, note, at FROM asset_refs
             WHERE asset_id = ?1 ORDER BY at DESC",
        )?;
        let rows = stmt
            .query_map(params![asset_id], |r| {
                Ok(AssetRefRow {
                    id: r.get(0)?,
                    asset_id: r.get(1)?,
                    kind: r.get(2)?,
                    ref_id: r.get(3)?,
                    note: r.get(4)?,
                    at: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
