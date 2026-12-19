//! Store 领域方法：projects。

use super::*;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};

impl Store {
    pub fn set_project_root_dir(&self, id: &str, root_dir: &str) -> Result<ProjectRow> {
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
        crate::project_dir::check_owner(&root, Some(id))?;
        let existing = self.get_project(id)?;
        anyhow::ensure!(existing.is_some(), "项目不存在: {id}");
        {
            let conn = self
                .conn
                .lock()
                .map_err(|_| anyhow::anyhow!("数据库锁中毒"))?;
            let mut stmt = conn.prepare(
                "SELECT id, root_dir FROM projects WHERE root_dir IS NOT NULL AND id != ?1
                 UNION ALL
                 SELECT id, working_dir FROM sessions WHERE working_dir IS NOT NULL
                     AND (project_id IS NULL OR project_id != ?1)",
            )?;
            let rows = stmt.query_map(params![id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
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
        let root_str = root.display().to_string();
        let now = now_ms();
        {
            let conn = self
                .conn
                .lock()
                .map_err(|_| anyhow::anyhow!("数据库锁中毒"))?;
            let n = conn.execute(
                "UPDATE projects SET root_dir = ?2, updated_at = ?3 WHERE id = ?1",
                params![id, root_str, now],
            )?;
            anyhow::ensure!(n > 0, "项目不存在: {id}");
        }
        self.get_project(id)?
            .ok_or_else(|| anyhow::anyhow!("项目不存在: {id}"))
    }

    pub fn delete_project(&self, id: &str) -> Result<()> {
        let mut conn = self.conn();
        let exists: i64 = conn.query_row(
            "SELECT COUNT(*) FROM projects WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )?;
        anyhow::ensure!(exists > 0, "项目不存在: {id}");
        anyhow::ensure!(id != "default", "默认项目不可删除");
        let scopes: i64 = conn.query_row(
            "SELECT COUNT(*) FROM scopes WHERE project_id = ?1 AND status != 'deleted'",
            params![id],
            |r| r.get(0),
        )?;
        anyhow::ensure!(scopes == 0, "项目下仍有编排记录，不能删除；请先清理编排");
        let tx = conn.transaction()?;
        purge_project_rows(&tx, id)?;
        tx.execute("DELETE FROM projects WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    // ---------- 行业包（v11）----------

    /// 项目绑定行业包：记录绑定时的 `rev`，新会话继承该修订。
    pub fn bind_project_industry(&self, project_id: &str, pack_id: &str) -> Result<()> {
        let conn = self.conn();
        let rev: Option<i64> = conn
            .query_row(
                "SELECT rev FROM industry_packs WHERE id = ?1 AND deleted = 0",
                params![pack_id],
                |r| r.get(0),
            )
            .optional()?;
        let rev = rev.ok_or_else(|| anyhow::anyhow!("行业包不存在或已删除: {pack_id}"))?;
        let n = conn.execute(
            "UPDATE projects SET industry = ?2, industry_rev = ?3, updated_at = ?4 WHERE id = ?1",
            params![project_id, pack_id, rev, now_ms()],
        )?;
        anyhow::ensure!(n > 0, "项目不存在: {project_id}");
        Ok(())
    }

    pub fn unbind_project_industry(&self, project_id: &str) -> Result<()> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE projects SET industry = NULL, industry_rev = NULL, updated_at = ?2 WHERE id = ?1",
            params![project_id, now_ms()],
        )?;
        anyhow::ensure!(n > 0, "项目不存在: {project_id}");
        Ok(())
    }

    // ---------- 治理收件箱与审计查询（v12） ----------

    /// 暂停某项目全部启用中的定时，返回被暂停的 id（ADR 0014 D1）。
    pub fn pause_project_schedules(&self, project_id: &str) -> Result<Vec<String>> {
        let conn = self.conn();
        let ids: Vec<String> = {
            let mut stmt = conn.prepare(
                "SELECT id FROM schedules WHERE project_id = ?1 AND enabled = 1 ORDER BY created_at ASC",
            )?;
            let rows = stmt
                .query_map(params![project_id], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        if !ids.is_empty() {
            conn.execute(
                "UPDATE schedules SET enabled = 0, updated_at = ?2
                 WHERE project_id = ?1 AND enabled = 1",
                params![project_id, now_ms()],
            )?;
        }
        Ok(ids)
    }

    /// 混沌注入：让项目内 running 任务的租约立即到期（只作用当前项目）。
    pub fn expire_project_leases(&self, project_id: &str) -> Result<usize> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET lease_until = 0, updated_at = ?2
             WHERE project_id = ?1 AND status = 'running'",
            params![project_id, now_ms()],
        )?;
        Ok(n)
    }

    /// 重置：清空当前项目的编排账本（FR-ORCH-28）。事件表平时只追加，
    /// 这里是显式重置：事务内临时移除触发器，重建后保持只追加约束。
    pub fn reset_project_orchestration(&self, project_id: &str) -> Result<()> {
        let mut conn = self.conn();
        let open: i64 = conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE project_id = ?1
                AND status NOT IN ('verified','failed','cancelled')",
            params![project_id],
            |r| r.get(0),
        )?;
        anyhow::ensure!(open == 0, "还有 {open} 个未终态任务，不能重置");
        let tx = conn.transaction()?;
        tx.execute_batch(
            "DROP TRIGGER IF EXISTS task_events_no_update;
             DROP TRIGGER IF EXISTS task_events_no_delete;",
        )?;
        tx.execute(
            "DELETE FROM task_events WHERE project_id = ?1",
            params![project_id],
        )?;
        tx.execute(
            "DELETE FROM tasks WHERE project_id = ?1",
            params![project_id],
        )?;
        tx.execute(
            "DELETE FROM scopes WHERE project_id = ?1",
            params![project_id],
        )?;
        tx.execute(
            "DELETE FROM outbox WHERE project_id = ?1",
            params![project_id],
        )?;
        tx.execute_batch(
            "CREATE TRIGGER task_events_no_update
             BEFORE UPDATE ON task_events
             BEGIN SELECT RAISE(ABORT, 'task_events is append-only'); END;
             CREATE TRIGGER task_events_no_delete
             BEFORE DELETE ON task_events
             BEGIN SELECT RAISE(ABORT, 'task_events is append-only'); END;",
        )?;
        tx.commit()?;
        Ok(())
    }
}
