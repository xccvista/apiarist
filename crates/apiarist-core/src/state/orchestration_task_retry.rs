//! Store 领域方法：orchestration。

use super::*;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};

impl Store {
    /// 重试：只允许失败/取消的任务进入新 epoch；旧 epoch 事件只记录不覆盖。
    ///
    /// scope 必须随行复活：调度器只推进 running/paused 的 scope（见 orchestrator tick），
    /// 已收敛（done/failed）的 scope 里重试任务会永远 pending——r6b 实测死锁：
    /// CLI 回执「已重试」但任务再无调度事件。复活后任务重新走终态时，
    /// tick 会按 join 语义重新收敛 scope；stopped/deleted 是用户的显式终止，
    /// 重试直接拒绝，不再给出「已重试」的假承诺。
    pub fn retry_task(&self, id: &str) -> Result<bool> {
        let scope: Option<(String, String, String)> = {
            let conn = self.conn();
            conn.query_row(
                "SELECT t.scope_id, s.project_id, s.status
                 FROM tasks t JOIN scopes s ON s.id = t.scope_id
                 WHERE t.id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?
        };
        if let Some((_, _, status)) = &scope {
            anyhow::ensure!(
                !matches!(status.as_str(), "stopped" | "deleted"),
                "编排已停止或删除，不能重试任务；请新建编排重新派发"
            );
        }
        let n = {
            let conn = self.conn();
            conn.execute(
                "UPDATE tasks SET status = 'pending', epoch = epoch + 1, watchdog = 'normal',
                        lease_until = NULL, budget_remaining_ms = NULL, claim_json = NULL,
                        evidence_json = NULL, verdict = NULL, updated_at = ?2
                 WHERE id = ?1 AND status IN ('failed','cancelled')",
                params![id, now_ms()],
            )?
        };
        if n == 0 {
            return Ok(false);
        }
        if let Some((scope_id, project_id, status)) = scope {
            if status == "done" || status == "failed" {
                {
                    let conn = self.conn();
                    conn.execute(
                        "UPDATE scopes SET status = 'running', updated_at = ?2
                         WHERE id = ?1 AND status IN ('done','failed')",
                        params![scope_id, now_ms()],
                    )?;
                }
                self.append_task_event(TaskEventInput {
                    project_id: &project_id,
                    scope_id: Some(&scope_id),
                    task_id: Some(id),
                    kind: "scope.revived",
                    category: "control",
                    message: "任务重试：scope 从终态复活为 running",
                    payload: None,
                    dedupe_key: Some(&format!("scope-revived-{scope_id}-{id}")),
                })?;
            }
        }
        Ok(true)
    }
}
