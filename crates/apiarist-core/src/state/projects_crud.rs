//! Store 领域方法：projects。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

impl Store {
    /// 默认项目：空库首次启动时创建，并把未归属的遗留会话挂到默认项目。
    /// 固定 id 保证幂等；不覆盖用户已改过的名称。
    pub fn ensure_default_project(&self) -> Result<ProjectRow> {
        let now = now_ms();
        let conn = self.conn();
        conn.execute(
            "INSERT OR IGNORE INTO projects(id, name, status, created_at, updated_at)
             VALUES ('default', '默认项目', 'active', ?1, ?1)",
            params![now],
        )?;
        conn.execute(
            "UPDATE sessions SET project_id = 'default' WHERE project_id IS NULL",
            [],
        )?;
        drop(conn);
        self.get_project("default")?.context("默认项目写入后读不回")
    }

    pub fn create_project(&self, name: &str, root_dir: Option<&str>) -> Result<ProjectRow> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "项目名称不能为空");
        let id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO projects(id, name, root_dir, status, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'active', ?4, ?4)",
                params![id, name, root_dir, now],
            )?;
        }
        self.get_project(&id)?.context("项目写入后读不回")
    }

    /// 新建项目实例（FR-IND-30/31）：目录全局唯一且不与会话目录重叠，必须绑定未删除的行业包。
    pub fn create_project_bound(
        &self,
        name: &str,
        root_dir: &str,
        pack_id: &str,
    ) -> Result<ProjectRow> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "项目名称不能为空");
        let raw = std::path::Path::new(root_dir.trim());
        anyhow::ensure!(
            raw.is_absolute(),
            "项目工作目录必须是绝对路径：{}",
            raw.display()
        );
        anyhow::ensure!(
            raw.is_dir(),
            "项目工作目录不存在或不是目录：{}",
            raw.display()
        );
        let canonicalize =
            |p: &std::path::Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        let root = canonicalize(raw);
        crate::project_dir::check_owner(&root, None)?;
        let pack = self
            .get_industry_pack(pack_id)?
            .ok_or_else(|| anyhow::anyhow!("行业包不存在: {pack_id}"))?;
        anyhow::ensure!(!pack.deleted, "行业包已删除，不能绑定: {pack_id}");
        {
            let conn = self.conn();
            let mut stmt = conn.prepare(
                "SELECT id, root_dir FROM projects WHERE root_dir IS NOT NULL
                 UNION ALL
                 SELECT id, working_dir FROM sessions WHERE working_dir IS NOT NULL",
            )?;
            let rows =
                stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
            for row in rows {
                let (other_id, other_path) = row?;
                let other = canonicalize(std::path::Path::new(&other_path));
                anyhow::ensure!(
                    !crate::permission::covers_path(&root, &other)
                        && !crate::permission::covers_path(&other, &root),
                    "项目目录与已有项目/会话目录重叠（{other_id}）：{}",
                    root.display()
                );
            }
        }
        let id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO projects(id, name, root_dir, status, industry, industry_rev,
                    created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'active', ?4, ?5, ?6, ?6)",
                params![
                    id,
                    name,
                    root.to_string_lossy().to_string(),
                    pack_id,
                    pack.rev,
                    now
                ],
            )?;
        }
        self.get_project(&id)?.context("项目写入后读不回")
    }

    pub fn get_project(&self, id: &str) -> Result<Option<ProjectRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT p.id, p.name, p.root_dir, p.status, p.created_at, p.updated_at,
                        (SELECT COUNT(*) FROM sessions s WHERE s.project_id = p.id),
                        (SELECT COUNT(*) FROM scopes sc WHERE sc.project_id = p.id
                            AND sc.status IN ('running','paused')),
                        p.industry, p.industry_rev,
                        (SELECT COUNT(*) FROM assets a WHERE a.project_id = p.id AND a.state != 'deleted'),
                        (SELECT COUNT(*) FROM specs sp WHERE sp.project_id = p.id)
                 FROM projects p WHERE p.id = ?1",
                params![id],
                |r| {
                    Ok(ProjectRow {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        root_dir: r.get(2)?,
                        status: r.get(3)?,
                        created_at: r.get(4)?,
                        updated_at: r.get(5)?,
                        session_count: r.get(6)?,
                        open_scopes: r.get(7)?,
                        industry: r.get(8)?,
                        industry_rev: r.get(9)?,
                        asset_count: r.get(10)?,
                        spec_count: r.get(11)?,
                    })
                },
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_projects(&self) -> Result<Vec<ProjectRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT p.id, p.name, p.root_dir, p.status, p.created_at, p.updated_at,
                    (SELECT COUNT(*) FROM sessions s WHERE s.project_id = p.id),
                    (SELECT COUNT(*) FROM scopes sc WHERE sc.project_id = p.id
                        AND sc.status IN ('running','paused')),
                    p.industry, p.industry_rev,
                    (SELECT COUNT(*) FROM assets a WHERE a.project_id = p.id AND a.state != 'deleted'),
                    (SELECT COUNT(*) FROM specs sp WHERE sp.project_id = p.id)
             FROM projects p ORDER BY (p.id = 'default') DESC, p.created_at ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ProjectRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    root_dir: r.get(2)?,
                    status: r.get(3)?,
                    created_at: r.get(4)?,
                    updated_at: r.get(5)?,
                    session_count: r.get(6)?,
                    open_scopes: r.get(7)?,
                    industry: r.get(8)?,
                    industry_rev: r.get(9)?,
                    asset_count: r.get(10)?,
                    spec_count: r.get(11)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// # Errors
    ///
    /// - `name` 去空白后为空；
    /// - 项目不存在（`项目不存在: {id}`）；
    /// - 更新失败。
    pub fn rename_project(&self, id: &str, name: &str) -> Result<()> {
        let name = name.trim();
        anyhow::ensure!(!name.is_empty(), "项目名称不能为空");
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE projects SET name = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, name, now_ms()],
        )?;
        anyhow::ensure!(n > 0, "项目不存在: {id}");
        Ok(())
    }

    /// 归档前置校验（只读）：不产生副作用，供收件箱批准前调用。
    ///
    /// 归档项目（ADR 0014 D2）：默认项目不可归档；无未结束会话、无未终态任务。
    pub fn check_project_archivable(&self, id: &str) -> Result<()> {
        anyhow::ensure!(id != "default", "默认项目不可归档");
        let conn = self.conn();
        let status: String = conn
            .query_row(
                "SELECT status FROM projects WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?
            .with_context(|| format!("项目不存在: {id}"))?;
        anyhow::ensure!(status != "archived", "项目已归档: {id}");
        let live_sessions: i64 = conn.query_row(
            "SELECT COUNT(*) FROM sessions WHERE project_id = ?1 AND status != 'ended'",
            params![id],
            |r| r.get(0),
        )?;
        anyhow::ensure!(
            live_sessions == 0,
            "仍有 {live_sessions} 个未结束会话，不能归档"
        );
        let open_tasks: i64 = conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE project_id = ?1
             AND status NOT IN ('verified','failed','cancelled')",
            params![id],
            |r| r.get(0),
        )?;
        anyhow::ensure!(open_tasks == 0, "仍有 {open_tasks} 个未终态任务，不能归档");
        Ok(())
    }

    /// 删除项目：仍有编排记录时拒绝（可归档），避免把任务与事件一起抹掉。
    /// 归档项目（ADR 0014 D2）：前置条件见 [`Self::check_project_archivable`]。
    /// 只改 `projects.status`，不移动或删除用户源码目录。
    pub fn archive_project(&self, id: &str) -> Result<()> {
        self.check_project_archivable(id)?;
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE projects SET status = 'archived', updated_at = ?2
             WHERE id = ?1 AND status != 'archived'",
            params![id, now_ms()],
        )?;
        anyhow::ensure!(n > 0, "项目已归档: {id}");
        Ok(())
    }
}
