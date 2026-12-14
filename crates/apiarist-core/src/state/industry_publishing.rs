//! Store 领域方法：industry。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

impl Store {
    /// 发布草稿：写入 `rev + 1` 的不可变修订、更新注册表摘要并删除草稿。
    pub fn publish_pack_draft(
        &self,
        pack_id: &str,
        author: Option<&str>,
        note: Option<&str>,
    ) -> Result<PackRevisionRow> {
        let (new_rev, rev_id) = {
            let mut conn = self.conn();
            let now = now_ms();
            let tx = conn.transaction()?;
            let draft = tx
                .query_row(
                    "SELECT pack_id, base_rev, rev, data_json, digest, changes_json, author, note,
                            created_at, updated_at
                     FROM pack_drafts WHERE pack_id = ?1",
                    params![pack_id],
                    pack_draft_from_row,
                )
                .optional()?;
            let draft = draft.ok_or_else(|| anyhow::anyhow!("没有待发布草稿: {pack_id}"))?;
            let current: i64 = tx.query_row(
                "SELECT rev FROM industry_packs WHERE id = ?1",
                params![pack_id],
                |r| r.get(0),
            )?;
            anyhow::ensure!(
                draft.base_rev == current && draft.rev == current + 1,
                "草稿已过期（基于 rev {}，当前 rev {current}）",
                draft.base_rev
            );
            let name = pack_field(&draft.data, "name")?;
            let version = draft
                .data
                .get("version")
                .and_then(|v| v.as_str())
                .unwrap_or("0.1.0")
                .to_string();
            let industry = draft
                .data
                .get("industry")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let summary = draft
                .data
                .get("summary")
                .and_then(|v| v.as_str())
                .map(str::to_string);
            let data_json = serde_json::to_string(&draft.data)?;
            let rev_id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO pack_revisions(id, pack_id, rev, data_json, digest, note, author, published_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    rev_id,
                    pack_id,
                    draft.rev,
                    data_json,
                    draft.digest,
                    note.or(draft.note.as_deref()),
                    author.unwrap_or(&draft.author),
                    now
                ],
            )?;
            tx.execute(
                "UPDATE industry_packs SET name = ?2, version = ?3, industry = ?4, summary = ?5,
                    rev = ?6, digest = ?7, updated_at = ?8
                 WHERE id = ?1",
                params![
                    pack_id,
                    name,
                    version,
                    industry,
                    summary,
                    draft.rev,
                    draft.digest,
                    now
                ],
            )?;
            tx.execute(
                "DELETE FROM pack_drafts WHERE pack_id = ?1",
                params![pack_id],
            )?;
            tx.commit()?;
            (draft.rev, rev_id)
        };
        self.get_pack_revision(pack_id, new_rev)?
            .with_context(|| format!("修订写入后读不回: {rev_id}"))
    }

    pub fn discard_pack_draft(&self, pack_id: &str) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "DELETE FROM pack_drafts WHERE pack_id = ?1",
            params![pack_id],
        )?;
        Ok(n > 0)
    }

    /// 软删除 / 恢复。删除前拒绝仍有项目绑定的包（FR-IND-05）。
    pub fn set_industry_pack_deleted(&self, id: &str, deleted: bool) -> Result<()> {
        let conn = self.conn();
        if deleted {
            let bound: i64 = conn.query_row(
                "SELECT COUNT(*) FROM projects WHERE industry = ?1",
                params![id],
                |r| r.get(0),
            )?;
            anyhow::ensure!(bound == 0, "行业包仍被 {bound} 个项目绑定，需先解绑");
        }
        let n = conn.execute(
            "UPDATE industry_packs SET deleted = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, if deleted { 1 } else { 0 }, now_ms()],
        )?;
        anyhow::ensure!(n > 0, "行业包不存在: {id}");
        Ok(())
    }

    pub fn latest_spec_revision(&self, spec_id: &str) -> Result<Option<SpecRevisionRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT id, spec_id, rev, source_path, content_hash, created_at
                 FROM spec_revisions WHERE spec_id = ?1 ORDER BY rev DESC LIMIT 1",
                params![spec_id],
                spec_revision_from_row,
            )
            .optional()?;
        Ok(row)
    }

    /// 确保存在修订；没有时创建 `rev = 1` 的未发布修订（`content_hash = unpublished`）。
    pub fn ensure_spec_revision(&self, spec_id: &str) -> Result<SpecRevisionRow> {
        if let Some(r) = self.latest_spec_revision(spec_id)? {
            return Ok(r);
        }
        self.create_spec_revision(spec_id, None, "unpublished")
    }

    pub fn create_spec_revision(
        &self,
        spec_id: &str,
        source_path: Option<&str>,
        content_hash: &str,
    ) -> Result<SpecRevisionRow> {
        let exists: i64 = {
            let conn = self.conn();
            conn.query_row(
                "SELECT COUNT(*) FROM specs WHERE id = ?1",
                params![spec_id],
                |r| r.get(0),
            )?
        };
        anyhow::ensure!(exists > 0, "需求不存在: {spec_id}");
        let id = uuid::Uuid::new_v4().to_string();
        {
            let conn = self.conn();
            let rev: i64 = conn.query_row(
                "SELECT COALESCE(MAX(rev), 0) + 1 FROM spec_revisions WHERE spec_id = ?1",
                params![spec_id],
                |r| r.get(0),
            )?;
            conn.execute(
                "INSERT INTO spec_revisions(id, spec_id, rev, source_path, content_hash, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![id, spec_id, rev, source_path, content_hash, now_ms()],
            )?;
        }
        self.latest_spec_revision(spec_id)?
            .context("需求修订写入后读不回")
    }
}
