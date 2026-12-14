//! Store 领域方法：knowledge。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

impl Store {
    /// # Errors
    ///
    /// - `name` 去空白后为空；
    /// - 落库失败，或写入后读不回（理论上不应发生）。
    pub fn create_spec(&self, project_id: &str, name: &str) -> Result<SpecRow> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "需求名称不能为空");
        let id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO specs(id, project_id, name, status, created_at)
                 VALUES (?1, ?2, ?3, 'active', ?4)",
                params![id, project_id, name, now],
            )?;
        }
        self.get_spec(&id)?.context("需求写入后读不回")
    }

    pub fn get_spec(&self, id: &str) -> Result<Option<SpecRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT id, project_id, name, status, created_at FROM specs WHERE id = ?1",
                params![id],
                spec_from_row,
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_specs(&self, project_id: &str) -> Result<Vec<SpecRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, project_id, name, status, created_at FROM specs
             WHERE project_id = ?1 ORDER BY created_at ASC",
        )?;
        let rows = stmt
            .query_map(params![project_id], spec_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn delete_spec(&self, id: &str) -> Result<()> {
        let conn = self.conn();
        let n = conn.execute("DELETE FROM specs WHERE id = ?1", params![id])?;
        anyhow::ensure!(n > 0, "需求不存在: {id}");
        Ok(())
    }

    // ---------- 需求链路（v5 DDL，v14 起有生产读写）----------

    pub fn list_spec_requirements(&self, spec_rev_id: &str) -> Result<Vec<SpecRequirementRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, spec_rev_id, key, title, acceptance FROM spec_requirements
             WHERE spec_rev_id = ?1 ORDER BY key ASC",
        )?;
        let rows = stmt
            .query_map(params![spec_rev_id], |r| {
                Ok(SpecRequirementRow {
                    id: r.get(0)?,
                    spec_rev_id: r.get(1)?,
                    key: r.get(2)?,
                    title: r.get(3)?,
                    acceptance: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn add_spec_requirement(
        &self,
        spec_rev_id: &str,
        key: &str,
        title: &str,
        acceptance: Option<&str>,
    ) -> Result<SpecRequirementRow> {
        let key = key.trim();
        let title = title.trim();
        anyhow::ensure!(!key.is_empty(), "需求条目 key 不能为空");
        anyhow::ensure!(!title.is_empty(), "需求条目标题不能为空");
        let id = uuid::Uuid::new_v4().to_string();
        {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO spec_requirements(id, spec_rev_id, key, title, acceptance)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, spec_rev_id, key, title, acceptance],
            )?;
        }
        Ok(SpecRequirementRow {
            id,
            spec_rev_id: spec_rev_id.to_string(),
            key: key.to_string(),
            title: title.to_string(),
            acceptance: acceptance.map(str::to_string),
        })
    }

    /// 追加一条链路引用；同一 `(req, kind, ref)` 重复写入返回 `false`（幂等）。
    pub fn add_requirement_link(
        &self,
        req_id: &str,
        kind: &str,
        ref_id: &str,
        segment: &str,
    ) -> Result<bool> {
        anyhow::ensure!(
            matches!(
                kind,
                "session" | "message" | "task" | "audit" | "asset" | "inbox" | "checker"
            ),
            "链路类型不合法: {kind}"
        );
        anyhow::ensure!(
            matches!(
                segment,
                "intent"
                    | "plan"
                    | "execute"
                    | "evidence"
                    | "govern"
                    | "change"
                    | "asset"
                    | "trace"
            ),
            "链路段不合法: {segment}"
        );
        anyhow::ensure!(!ref_id.trim().is_empty(), "链路引用不能为空");
        let conn = self.conn();
        let n = conn.execute(
            "INSERT OR IGNORE INTO requirement_links(req_id, kind, ref_id, segment, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![req_id, kind, ref_id, segment, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// 按引用反查需求链接（kind='session' 等），用于「会话 → Spec 进度」。
    pub fn list_requirement_links_for_ref(
        &self,
        kind: &str,
        ref_id: &str,
    ) -> Result<Vec<RequirementLinkRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, req_id, kind, ref_id, segment, created_at
             FROM requirement_links WHERE kind = ?1 AND ref_id = ?2
             ORDER BY created_at ASC, id ASC",
        )?;
        let rows = stmt.query_map(params![kind, ref_id], |r| {
            Ok(RequirementLinkRow {
                id: r.get(0)?,
                req_id: r.get(1)?,
                kind: r.get(2)?,
                ref_id: r.get(3)?,
                segment: r.get(4)?,
                created_at: r.get(5)?,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    /// 需求条目所属的 `(spec_id, spec_rev_id)`；条目不存在返回 None。
    pub fn spec_for_requirement(&self, req_id: &str) -> Result<Option<(String, String)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT r.spec_id, r.id FROM spec_requirements sr
             JOIN spec_revisions r ON r.id = sr.spec_rev_id
             WHERE sr.id = ?1",
        )?;
        let mut rows = stmt.query_map(params![req_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        match rows.next() {
            Some(v) => Ok(Some(v?)),
            None => Ok(None),
        }
    }

    /// 某修订下全部需求条目的链路引用（按创建序）。
    pub fn list_requirement_links_for_rev(
        &self,
        spec_rev_id: &str,
    ) -> Result<Vec<RequirementLinkRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT l.id, l.req_id, l.kind, l.ref_id, l.segment, l.created_at
             FROM requirement_links l
             JOIN spec_requirements r ON r.id = l.req_id
             WHERE r.spec_rev_id = ?1 ORDER BY l.created_at ASC, l.id ASC",
        )?;
        let rows = stmt
            .query_map(params![spec_rev_id], |r| {
                Ok(RequirementLinkRow {
                    id: r.get(0)?,
                    req_id: r.get(1)?,
                    kind: r.get(2)?,
                    ref_id: r.get(3)?,
                    segment: r.get(4)?,
                    created_at: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// # Errors
    ///
    /// - `name` 去空白后为空；
    /// - `spec_id` 对应需求不存在，或该需求不属于 `project_id`；
    /// - 落库失败 / 写入后读不回。
    pub fn create_kn_source(
        &self,
        project_id: &str,
        spec_id: &str,
        name: &str,
        path: Option<&str>,
        body: &str,
    ) -> Result<KnSourceRow> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "源文档名称不能为空");
        let spec = self
            .get_spec(spec_id)?
            .ok_or_else(|| anyhow::anyhow!("需求不存在: {spec_id}"))?;
        anyhow::ensure!(spec.project_id == project_id, "需求不属于该项目");
        let id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        let hash = sha256_hex(body.as_bytes());
        {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO kn_sources(id, project_id, spec_id, name, path, body, content_hash,
                    dirty, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0, ?8, ?8)",
                params![id, project_id, spec_id, name, path, body, hash, now],
            )?;
        }
        self.get_kn_source(&id)?.context("源文档写入后读不回")
    }
}
