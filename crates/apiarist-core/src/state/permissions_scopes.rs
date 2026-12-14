//! Store 领域方法：permissions。

use super::*;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};

impl Store {
    /// 参数坞：调整编排上限（FR-ORCH-15）。只改 scopes 行，不触碰 tasks。
    pub fn update_scope(
        &self,
        project_id: &str,
        scope_id: &str,
        max_tasks: i64,
        concurrency: i64,
        budget_ms: i64,
    ) -> Result<bool> {
        anyhow::ensure!((1..=5).contains(&max_tasks), "max_tasks 取值 1–5");
        anyhow::ensure!((1..=5).contains(&concurrency), "concurrency 取值 1–5");
        let budget_ms = budget_ms.clamp(5_000, 60_000);
        let conn = self.conn();
        let current: Option<(String, String, String)> = conn
            .query_row(
                "SELECT project_id, status, COALESCE(budget_json, '{}') FROM scopes WHERE id = ?1",
                params![scope_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((pid, status, budget_json)) = current else {
            return Ok(false);
        };
        anyhow::ensure!(pid == project_id, "编排不属于该项目");
        anyhow::ensure!(
            matches!(status.as_str(), "running" | "paused"),
            "编排已结束（{status}），参数不可再调整"
        );
        let mut budget: serde_json::Value =
            serde_json::from_str(&budget_json).unwrap_or_else(|_| serde_json::json!({}));
        if !budget.is_object() {
            budget = serde_json::json!({});
        }
        budget["budgetMs"] = serde_json::json!(budget_ms);
        let n = conn.execute(
            "UPDATE scopes SET max_tasks = ?3, concurrency = ?4, budget_json = ?5,
                    updated_at = ?6
              WHERE id = ?1 AND project_id = ?2 AND status IN ('running','paused')",
            params![
                scope_id,
                project_id,
                max_tasks,
                concurrency,
                budget.to_string(),
                now_ms()
            ],
        )?;
        Ok(n > 0)
    }

    pub fn get_scope(&self, id: &str) -> Result<Option<ScopeRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                &format!("{SCOPE_SELECT} WHERE sc.id = ?1"),
                params![id],
                map_scope_row,
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_scopes(&self, project_id: &str, include_deleted: bool) -> Result<Vec<ScopeRow>> {
        let conn = self.conn();
        let sql = format!(
            "{SCOPE_SELECT} WHERE sc.project_id = ?1 {} ORDER BY sc.created_at DESC",
            if include_deleted {
                ""
            } else {
                "AND sc.status != 'deleted'"
            }
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params![project_id], map_scope_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Scope 状态迁移；`deleted` 只允许在所有任务终态后进入（软删除）。
    pub fn set_scope_status(&self, id: &str, status: &str) -> Result<bool> {
        let conn = self.conn();
        if status == "deleted" {
            let open: i64 = conn.query_row(
                "SELECT COUNT(*) FROM tasks WHERE scope_id = ?1
                    AND status NOT IN ('verified','failed','cancelled')",
                params![id],
                |r| r.get(0),
            )?;
            anyhow::ensure!(open == 0, "还有 {} 个未终态任务，不能删除编排", open);
        }
        let n = conn.execute(
            "UPDATE scopes SET status = ?2, updated_at = ?3
             WHERE id = ?1 AND status NOT IN ('done','failed','deleted')",
            params![id, status, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// 设置编排接管模式：auto 正常派发；human 暂停且不再派发新任务。
    pub fn set_scope_control_mode(&self, id: &str, mode: &str) -> Result<()> {
        anyhow::ensure!(
            mode == "auto" || mode == "human",
            "control_mode 必须是 auto 或 human"
        );
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE scopes SET control_mode = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, mode, now_ms()],
        )?;
        anyhow::ensure!(n > 0, "编排不存在: {id}");
        Ok(())
    }

    // ---------- 编排：tasks ----------

    /// 暂停 Scope 时冻结其非终态任务（等待授权也一并暂停，租约清空）。
    pub fn pause_scope_tasks(&self, scope_id: &str) -> Result<usize> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET status = 'paused', lease_until = NULL, updated_at = ?2
             WHERE scope_id = ?1 AND status IN ('pending','running','awaiting')",
            params![scope_id, now_ms()],
        )?;
        Ok(n)
    }

    /// 恢复 Scope 时把暂停任务放回待调度队列（预算与租约由调度器重新发放）。
    pub fn resume_scope_tasks(&self, scope_id: &str) -> Result<usize> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET status = 'pending', updated_at = ?2
             WHERE scope_id = ?1 AND status = 'paused'",
            params![scope_id, now_ms()],
        )?;
        Ok(n)
    }
}
