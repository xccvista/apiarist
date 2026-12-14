//! Store：`tasks` 的运行期推进 —— 看门狗阶梯升级、进度预算扣减、完成声明提交。

use super::*;
use anyhow::Result;
use rusqlite::params;

impl Store {
    /// 看门狗阶梯：suspect / probe 只升级，不回退；同时给一次很短的新租约。
    pub fn escalate_watchdog(&self, id: &str, state: &str, lease_until: i64) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET watchdog = ?2, lease_until = ?3, updated_at = ?4
             WHERE id = ?1 AND status = 'running' AND watchdog != ?2",
            params![id, state, lease_until, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// 运行中扣减进度预算；返回扣减后的剩余毫秒（None = 等待授权，预算挂起为 ∞）。
    pub fn tick_budget(&self, id: &str, elapsed_ms: i64) -> Result<Option<i64>> {
        let conn = self.conn();
        conn.execute(
            "UPDATE tasks SET budget_remaining_ms = budget_remaining_ms - ?2, updated_at = ?3
             WHERE id = ?1 AND status = 'running' AND budget_remaining_ms IS NOT NULL",
            params![id, elapsed_ms, now_ms()],
        )?;
        let left: Option<i64> = conn.query_row(
            "SELECT budget_remaining_ms FROM tasks WHERE id = ?1",
            params![id],
            |r| r.get(0),
        )?;
        Ok(left)
    }

    /// 完成声明 + 证据：交给 harness 机械验证（14/15：完成是声称不是返回值）。
    /// 无 claim / 无证据时直接判 failed，不进入 verified。
    pub fn submit_claim(
        &self,
        id: &str,
        claim: &serde_json::Value,
        evidence: &serde_json::Value,
    ) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET status = 'verifying', claim_json = ?2, evidence_json = ?3, updated_at = ?4
             WHERE id = ?1 AND status IN ('running','awaiting','verifying')",
            params![id, claim.to_string(), evidence.to_string(), now_ms()],
        )?;
        Ok(n > 0)
    }
}
