//! Store 领域方法：sessions。

use super::*;
use anyhow::Result;
use rusqlite::params;

impl Store {
    /// 会话产出的资产（会话结束时批量转冷归档用）。
    pub fn list_assets_by_session(&self, session_id: &str) -> Result<Vec<AssetRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {ASSET_COLUMNS} FROM assets WHERE session_id = ?1 ORDER BY created_at ASC"
        ))?;
        let rows = stmt
            .query_map(params![session_id], asset_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 记录任务关联的会话（如 worker 子会话追溯凭据）。
    ///
    /// 注意：调度派发（`orchestrator::dispatch`）不再用它覆写 `parent_session_id`——
    /// 该列保留给「创建编排的会话」，父会话进度通知（`orchestrator::notify`）依赖它；
    /// worker 子会话 id 记入 `task.claimed` 事件 payload。
    pub fn attach_task_session(&self, task_id: &str, session_id: &str) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET parent_session_id = ?2, updated_at = ?3 WHERE id = ?1",
            params![task_id, session_id, now_ms()],
        )?;
        Ok(n > 0)
    }
}
