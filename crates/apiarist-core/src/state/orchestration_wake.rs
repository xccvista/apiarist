//! Store 领域方法：编排收敛（wake_outbox 同事务落库）与推送唤醒投递标记（台账 D9）。
//!
//! 铁律「禁止先提交再插 outbox」：scope 置终态与 wake_outbox 行必须在**同一事务**里，
//! 进程在两条语句之间崩溃不会留下「收敛了但没有唤醒凭据」的窗口。幂等双保险：
//! 终态迁移守卫（已 done/failed/deleted 不再迁移）+ `dedupe_key` UNIQUE
//! （`ON CONFLICT DO NOTHING`，重复收敛直接忽略并留 debug 日志）。

use super::*;
use anyhow::Result;
use rusqlite::params;

impl Store {
    /// Scope 收敛：置 `done` / `failed`，并在同一事务内落 wake_outbox 行（D9）。
    ///
    /// 收件人只由 `wake_session`（创建期固化的 `scopes.notify_session`）决定，**不判
    /// `source`**；`None` = 无收件人，本方法不写唤醒行，由调用方负责收件箱 + warn 兜底。
    ///
    /// # Errors
    ///
    /// - `status` 不是 `done` / `failed`（收敛语义之外的迁移仍走 [`Self::set_scope_status`]）；
    /// - 落库失败。
    ///
    /// 返回是否发生了终态迁移；false = 该 scope 已是终态（重复收敛，忽略）。
    pub fn converge_scope(
        &self,
        id: &str,
        status: &str,
        wake_session: Option<&str>,
    ) -> Result<bool> {
        anyhow::ensure!(
            matches!(status, "done" | "failed"),
            "收敛只接受 done / failed，收到: {status}"
        );
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let n = tx.execute(
            "UPDATE scopes SET status = ?2, updated_at = ?3
             WHERE id = ?1 AND status NOT IN ('done','failed','deleted')",
            params![id, status, now_ms()],
        )?;
        if n == 0 {
            // 已是终态：重复收敛事件到此为止，不再写唤醒行。
            log::debug!("编排 {id} 已是终态，收敛重复忽略");
            return Ok(false);
        }
        if let Some(session) = wake_session {
            tx.execute(
                "INSERT INTO wake_outbox(scope_id, session_id, reason, dedupe_key, created_at)
                 VALUES (?1, ?2, 'scope_terminal', ?3, ?4)
                 ON CONFLICT(dedupe_key) DO NOTHING",
                params![id, session, format!("wake-{id}"), now_ms()],
            )?;
        }
        tx.commit()?;
        Ok(true)
    }

    /// 未投递的唤醒行（relay 的消费入口；按落库时间升序，最旧的先投）。
    ///
    /// # Errors
    ///
    /// 查询失败（库不可读）。
    pub fn pending_wake(&self, limit: i64) -> Result<Vec<WakeRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, scope_id, session_id, reason, created_at FROM wake_outbox
             WHERE delivered_at IS NULL ORDER BY created_at ASC, id ASC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit.max(1)], |r| {
                Ok(WakeRow {
                    id: r.get(0)?,
                    scope_id: r.get(1)?,
                    session_id: r.get(2)?,
                    reason: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 投递成功标记：relay 只有在收件人会话真的起了一轮之后才调用（at-least-once）。
    ///
    /// # Errors
    ///
    /// 落库失败（行会保持未投递，下轮 relay 重投）。
    pub fn mark_wake_delivered(&self, id: i64) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "UPDATE wake_outbox SET delivered_at = ?2 WHERE id = ?1",
            params![id, now_ms()],
        )?;
        Ok(())
    }
}
