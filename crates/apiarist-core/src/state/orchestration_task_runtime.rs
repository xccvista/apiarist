//! Store：`tasks` 的运行期推进 —— 看门狗阶梯升级、进度预算扣减、完成声明提交与核对终态收口。

use super::*;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};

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

    /// 完成声明 + 证据：交给核对流程裁定（完成是声称不是返回值）。
    /// 核对中（`verifying`）拒绝覆盖送审材料以防 TOCTOU（ADR 0041 D4）；
    /// 其他非 `running`/`awaiting` 状态返回 `Ok(false)` 以保留迟到产物围栏语义。
    pub fn submit_claim(
        &self,
        id: &str,
        claim: &serde_json::Value,
        evidence: &serde_json::Value,
    ) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET status = 'verifying', claim_json = ?2, evidence_json = ?3, updated_at = ?4
             WHERE id = ?1 AND status IN ('running','awaiting')",
            params![id, claim.to_string(), evidence.to_string(), now_ms()],
        )?;
        if n > 0 {
            return Ok(true);
        }
        let status: Option<String> = conn
            .query_row("SELECT status FROM tasks WHERE id = ?1", params![id], |r| {
                r.get(0)
            })
            .optional()?;
        if status.as_deref() == Some("verifying") {
            anyhow::bail!("任务正在核对中，核对中不可改写材料");
        }
        Ok(false)
    }

    /// 读取送审材料原始 JSON 文本，供核对派发与快照条件收口比对（不二次序列化）。
    pub fn task_material_raw(&self, id: &str) -> Result<Option<(Option<String>, Option<String>)>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT claim_json, evidence_json FROM tasks WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(row)
    }

    /// 核对链路专用原子终态写入（ADR 0041 D4）：仅在任务仍处 `verifying`、
    /// `epoch` 未变且 `claim_json`/`evidence_json` 与送审快照逐字节一致时落终态。
    /// 不改 `finish_task` 语义；期间被取消或人工裁决时返回 `Ok(false)`。
    pub fn finish_verifying_if_snapshot(
        &self,
        id: &str,
        status: &str,
        verdict: Option<&str>,
        epoch: i64,
        claim_json: Option<&str>,
        evidence_json: Option<&str>,
    ) -> Result<bool> {
        anyhow::ensure!(
            matches!(status, "verified" | "failed"),
            "核对终态仅允许 verified/failed: {status}"
        );
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET status = ?2, verdict = ?3, lease_until = NULL,
                    budget_remaining_ms = NULL, updated_at = ?4
             WHERE id = ?1 AND status = 'verifying' AND epoch = ?5
               AND claim_json IS ?6 AND evidence_json IS ?7",
            params![
                id,
                status,
                verdict,
                now_ms(),
                epoch,
                claim_json,
                evidence_json
            ],
        )?;
        Ok(n > 0)
    }

    /// 指定来源状态前提的单语句终态迁移（ADR 0041 D5：`task/verdict` 的
    /// `verified` 仅限当前 `status='verifying'`）。`from_status` 即唯一合法来源状态。
    pub fn finish_task_if_status(
        &self,
        id: &str,
        status: &str,
        verdict: Option<&str>,
        from_status: &str,
    ) -> Result<bool> {
        anyhow::ensure!(
            matches!(status, "verified" | "failed"),
            "非法终态: {status}"
        );
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET status = ?2, verdict = ?3, lease_until = NULL,
                    budget_remaining_ms = NULL, updated_at = ?4
             WHERE id = ?1 AND status = ?5",
            params![id, status, verdict, now_ms(), from_status],
        )?;
        Ok(n > 0)
    }
}
