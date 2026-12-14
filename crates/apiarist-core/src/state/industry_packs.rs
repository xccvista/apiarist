//! Store 领域方法：industry。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

impl Store {
    /// 注册新包：`rev = 1`，同时写入第一条不可变修订。
    /// 已存在同 id（含软删除）时拒绝；恢复请走 `set_industry_pack_deleted`。
    pub fn insert_industry_pack(
        &self,
        data: &serde_json::Value,
        digest: &str,
        author: &str,
        note: Option<&str>,
    ) -> Result<IndustryPackRow> {
        let id = pack_field(data, "id")?;
        let name = pack_field(data, "name")?;
        let version = data
            .get("version")
            .and_then(|v| v.as_str())
            .unwrap_or("0.1.0")
            .to_string();
        let industry = data
            .get("industry")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let summary = data
            .get("summary")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let now = now_ms();
        let rev_id = uuid::Uuid::new_v4().to_string();
        let data_json = serde_json::to_string(data)?;
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let exists: i64 = tx.query_row(
                "SELECT COUNT(*) FROM industry_packs WHERE id = ?1",
                params![&id],
                |r| r.get(0),
            )?;
            anyhow::ensure!(exists == 0, "行业包 id 已存在: {id}");
            tx.execute(
                "INSERT INTO industry_packs(id, name, version, industry, summary, rev, digest,
                    deleted, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, 0, ?7, ?7)",
                params![&id, &name, &version, &industry, &summary, digest, now],
            )?;
            tx.execute(
                "INSERT INTO pack_revisions(id, pack_id, rev, data_json, digest, note, author, published_at)
                 VALUES (?1, ?2, 1, ?3, ?4, ?5, ?6, ?7)",
                params![rev_id, &id, data_json, digest, note, author, now],
            )?;
            tx.commit()?;
        }
        self.get_industry_pack(&id)?.context("行业包写入后读不回")
    }

    pub fn get_industry_pack(&self, id: &str) -> Result<Option<IndustryPackRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                &format!("{PACK_SELECT} WHERE p.id = ?1"),
                params![id],
                Self::pack_from_row,
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_industry_packs(&self, include_deleted: bool) -> Result<Vec<IndustryPackRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "{PACK_SELECT} WHERE (?1 = 1 OR p.deleted = 0)
             ORDER BY p.deleted ASC, p.created_at ASC"
        ))?;
        let rows = stmt
            .query_map(params![include_deleted], Self::pack_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn get_pack_revision(&self, pack_id: &str, rev: i64) -> Result<Option<PackRevisionRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT id, pack_id, rev, data_json, digest, note, author, published_at
                 FROM pack_revisions WHERE pack_id = ?1 AND rev = ?2",
                params![pack_id, rev],
                pack_revision_from_row,
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_pack_revisions(&self, pack_id: &str, limit: i64) -> Result<Vec<PackRevisionRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, pack_id, rev, data_json, digest, note, author, published_at
             FROM pack_revisions WHERE pack_id = ?1 ORDER BY rev DESC LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![pack_id, limit], pack_revision_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn get_pack_draft(&self, pack_id: &str) -> Result<Option<PackDraftRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT pack_id, base_rev, rev, data_json, digest, changes_json, author, note,
                        created_at, updated_at
                 FROM pack_drafts WHERE pack_id = ?1",
                params![pack_id],
                pack_draft_from_row,
            )
            .optional()?;
        Ok(row)
    }

    /// 生成 / 更新草稿：`rev = 当前正式 rev + 1`，正式修订与 digest 不变。
    pub fn upsert_pack_draft(
        &self,
        pack_id: &str,
        data: &serde_json::Value,
        digest: &str,
        changes: &serde_json::Value,
        author: &str,
        note: Option<&str>,
    ) -> Result<PackDraftRow> {
        let data_json = serde_json::to_string(data)?;
        let changes_json = serde_json::to_string(changes)?;
        let now = now_ms();
        {
            let mut conn = self.conn();
            let tx = conn.transaction()?;
            let current: Option<i64> = tx
                .query_row(
                    "SELECT rev FROM industry_packs WHERE id = ?1 AND deleted = 0",
                    params![pack_id],
                    |r| r.get(0),
                )
                .optional()?;
            let current =
                current.ok_or_else(|| anyhow::anyhow!("行业包不存在或已删除: {pack_id}"))?;
            let exists: Option<(i64, i64)> = tx
                .query_row(
                    "SELECT base_rev, created_at FROM pack_drafts WHERE pack_id = ?1",
                    params![pack_id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let (base_rev, created_at) = match exists {
                Some((base_rev, created_at)) => {
                    anyhow::ensure!(
                        base_rev == current,
                        "草稿基于 rev {base_rev}，但正式包已到 rev {current}；请放弃草稿后重新编辑"
                    );
                    (base_rev, created_at)
                }
                None => (current, now),
            };
            tx.execute(
                "INSERT INTO pack_drafts(pack_id, base_rev, rev, data_json, digest, changes_json,
                    author, note, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                 ON CONFLICT(pack_id) DO UPDATE SET
                    rev = excluded.rev, data_json = excluded.data_json,
                    digest = excluded.digest, changes_json = excluded.changes_json,
                    author = excluded.author, note = excluded.note,
                    updated_at = excluded.updated_at",
                params![
                    pack_id,
                    base_rev,
                    base_rev + 1,
                    data_json,
                    digest,
                    changes_json,
                    author,
                    note,
                    created_at,
                    now
                ],
            )?;
            tx.commit()?;
        }
        self.get_pack_draft(pack_id)?.context("草稿写入后读不回")
    }
}
