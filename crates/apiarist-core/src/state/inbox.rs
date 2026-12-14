//! Store 领域方法：inbox。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

impl Store {
    pub fn create_inbox_item(&self, item: InboxItemInput<'_>) -> Result<InboxItemRow> {
        let InboxItemInput {
            project_id,
            session_id,
            kind,
            title,
            reason,
            risk,
            payload,
            source,
        } = item;

        anyhow::ensure!(
            matches!(kind, "risk" | "blocked" | "notice"),
            "收件箱类型必须是 risk / blocked / notice"
        );
        anyhow::ensure!(
            matches!(risk, "low" | "medium" | "high"),
            "风险等级必须是 low / medium / high"
        );
        let title = title.trim();
        anyhow::ensure!(!title.is_empty(), "收件箱条目标题不能为空");
        let id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        let payload_json = payload.map(serde_json::to_string).transpose()?;
        {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO inbox_items(id, project_id, session_id, kind, title, reason, risk,
                    state, payload_json, source, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', ?8, ?9, ?10, ?10)",
                params![
                    id,
                    project_id,
                    session_id,
                    kind,
                    title,
                    reason,
                    risk,
                    payload_json,
                    source,
                    now
                ],
            )?;
        }
        self.get_inbox_item(&id)?.context("收件箱条目写入后读不回")
    }

    pub fn get_inbox_item(&self, id: &str) -> Result<Option<InboxItemRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                &format!("{INBOX_SELECT} WHERE id = ?1"),
                params![id],
                inbox_from_row,
            )
            .optional()?;
        Ok(row)
    }

    /// 按项目 / 状态 / 类型列出；`project_id = None` 表示全部项目（跨项目可见需标注）。
    pub fn list_inbox_items(
        &self,
        project_id: Option<&str>,
        state: Option<&str>,
        kind: Option<&str>,
        limit: i64,
    ) -> Result<Vec<InboxItemRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "{INBOX_SELECT}
             WHERE (?1 IS NULL OR project_id = ?1)
               AND (?2 IS NULL OR state = ?2)
               AND (?3 IS NULL OR kind = ?3)
             ORDER BY (state = 'pending') DESC, created_at DESC LIMIT ?4"
        ))?;
        let rows = stmt
            .query_map(params![project_id, state, kind, limit], inbox_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 裁定：只允许从 `pending` 迁移到终态（批准 / 拒绝 / 延期 / 已处理）。
    pub fn decide_inbox_item(&self, id: &str, state: &str, by: &str) -> Result<bool> {
        anyhow::ensure!(
            matches!(state, "approved" | "rejected" | "deferred" | "resolved"),
            "裁定状态必须是 approved / rejected / deferred / resolved"
        );
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE inbox_items SET state = ?2, decided_at = ?3, decided_by = ?4, updated_at = ?3
             WHERE id = ?1 AND state = 'pending'",
            params![id, state, now_ms(), by],
        )?;
        Ok(n > 0)
    }

    /// 批量裁定：逐条走 [`Self::decide_inbox_item`] 的同一约束（仅 pending 可迁移），
    /// 返回实际迁移条数。个别条目状态已变不会中断整批。
    pub fn decide_inbox_items(&self, ids: &[String], state: &str, by: &str) -> Result<usize> {
        anyhow::ensure!(
            matches!(state, "approved" | "rejected" | "deferred" | "resolved"),
            "裁定状态必须是 approved / rejected / deferred / resolved"
        );
        let mut decided = 0usize;
        for id in ids {
            if self.decide_inbox_item(id, state, by)? {
                decided += 1;
            }
        }
        Ok(decided)
    }

    pub fn inbox_pending_count(&self, project_id: Option<&str>) -> Result<i64> {
        let conn = self.conn();
        let n = conn.query_row(
            "SELECT COUNT(*) FROM inbox_items
             WHERE state = 'pending' AND (?1 IS NULL OR project_id = ?1)",
            params![project_id],
            |r| r.get(0),
        )?;
        Ok(n)
    }
}
