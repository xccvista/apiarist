//! Store：`outbox` 事件的待投递查询与投递结果标记。

use super::*;
use anyhow::Result;
use rusqlite::params;

impl Store {
    /// 取待投递事件（outbox）。投递失败由调度器递增 attempts 并顺延。
    pub fn pending_outbox(&self, limit: i64) -> Result<Vec<(String, String, String)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, topic, payload_json FROM outbox
             WHERE delivered_at IS NULL AND next_attempt_at <= ?1
             ORDER BY created_at ASC LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![now_ms(), limit.max(1)], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// C5 水位补投：只取 `created_at > after_ms` 的待投递事件。
    /// 投递游标只进不退，历史不重放（重连补投走 event/list）。
    pub fn pending_outbox_after(
        &self,
        after_ms: i64,
        limit: i64,
    ) -> Result<Vec<(String, String, String)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, topic, payload_json FROM outbox
             WHERE delivered_at IS NULL AND next_attempt_at <= ?1
               AND created_at > ?2
             ORDER BY created_at ASC LIMIT ?3",
        )?;
        let rows = stmt
            .query_map(params![now_ms(), after_ms, limit.max(1)], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// C5 水位补投基线：建库时最大 outbox `created_at`（0 = 空库）。
    pub fn max_outbox_created_at(&self) -> Result<i64> {
        let conn = self.conn();
        let v: i64 =
            conn.query_row("SELECT COALESCE(MAX(created_at), 0) FROM outbox", [], |r| {
                r.get(0)
            })?;
        Ok(v)
    }

    pub fn mark_outbox_delivered(&self, id: &str) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "UPDATE outbox SET delivered_at = ?2 WHERE id = ?1",
            params![id, now_ms()],
        )?;
        Ok(())
    }

    pub fn mark_outbox_failed(&self, id: &str) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "UPDATE outbox SET attempts = attempts + 1, next_attempt_at = ?2 WHERE id = ?1",
            params![id, now_ms() + 5_000],
        )?;
        Ok(())
    }
}
