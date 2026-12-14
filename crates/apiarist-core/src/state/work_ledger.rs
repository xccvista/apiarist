//! Store 领域方法：工作态账本（`work_ledger`，v31）。
//!
//! 账本是编排 scope 的「活约束清单」：修正、约束、未决问题、上下文缺口。
//! 只追加 + 显式关账（closed / superseded），不删行；读侧只关心 `active`。
//! 写入侧先做词表校验再落库，让报错可读（CHECK 是最后一道兜底）。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};
use serde::Serialize;

/// 账本条目 kind 词表（与 v31 CHECK 一致）。
const LEDGER_KINDS: &[&str] = &["correction", "constraint", "open_question", "context_gap"];

/// 工作态账本条目（`work_ledger`）。
#[derive(Debug, Clone, Serialize)]
pub struct LedgerRow {
    pub id: String,
    pub scope_id: String,
    pub kind: String,
    pub content: String,
    pub status: String,
    pub superseded_by: Option<String>,
    pub close_reason: Option<String>,
    pub seq: i64,
    pub created_at: i64,
}

const LEDGER_COLUMNS: &str =
    "id, scope_id, kind, content, status, superseded_by, close_reason, seq, created_at";

fn ledger_from_row(r: &rusqlite::Row) -> rusqlite::Result<LedgerRow> {
    Ok(LedgerRow {
        id: r.get(0)?,
        scope_id: r.get(1)?,
        kind: r.get(2)?,
        content: r.get(3)?,
        status: r.get(4)?,
        superseded_by: r.get(5)?,
        close_reason: r.get(6)?,
        seq: r.get(7)?,
        created_at: r.get(8)?,
    })
}

impl Store {
    /// 追加一条账本条目：`seq` 取 scope 内 `COALESCE(MAX(seq),0)+1`，写入后回读返回。
    pub fn append_ledger_entry(
        &self,
        scope_id: &str,
        kind: &str,
        content: &str,
    ) -> Result<LedgerRow> {
        anyhow::ensure!(
            LEDGER_KINDS.contains(&kind),
            "账本条目类型取值：{}",
            LEDGER_KINDS.join(" | ")
        );
        anyhow::ensure!(!content.trim().is_empty(), "账本条目内容不能为空");
        let id = uuid::Uuid::new_v4().to_string();
        let seq: i64 = {
            let conn = self.conn();
            conn.query_row(
                "SELECT COALESCE(MAX(seq), 0) + 1 FROM work_ledger WHERE scope_id = ?1",
                params![scope_id],
                |r| r.get(0),
            )?
        };
        {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO work_ledger(id, scope_id, kind, content, status, seq, created_at)
                 VALUES (?1, ?2, ?3, ?4, 'active', ?5, ?6)",
                params![id, scope_id, kind, content, seq, now_ms()],
            )?;
        }
        let conn = self.conn();
        conn.query_row(
            &format!("SELECT {LEDGER_COLUMNS} FROM work_ledger WHERE id = ?1"),
            params![&id],
            ledger_from_row,
        )
        .optional()?
        .context("账本条目写入后读不回")
    }

    /// 列出 scope 内全部活跃条目（`status='active'`，按 `seq` 升序——注入提示词的稳定顺序）。
    pub fn list_active_ledger(&self, scope_id: &str) -> Result<Vec<LedgerRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {LEDGER_COLUMNS} FROM work_ledger
             WHERE scope_id = ?1 AND status = 'active'
             ORDER BY seq"
        ))?;
        let rows = stmt
            .query_map(params![scope_id], ledger_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 关账：`active → closed`，留 `close_reason`。目标不存在或已非活跃时报错。
    pub fn close_ledger_entry(&self, id: &str, reason: &str) -> Result<()> {
        anyhow::ensure!(!reason.trim().is_empty(), "关账必须给出理由");
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE work_ledger SET status = 'closed', close_reason = ?2
             WHERE id = ?1 AND status = 'active'",
            params![id, reason],
        )?;
        anyhow::ensure!(n > 0, "账本条目不存在或已不在活跃态: {id}");
        Ok(())
    }

    /// 取代：`active → superseded`，记 `superseded_by` 与理由。语义同 close，
    /// 留给「这条被那条替代」的链式追溯。
    pub fn supersede_ledger_entry(&self, id: &str, by: &str, reason: &str) -> Result<()> {
        anyhow::ensure!(!by.trim().is_empty(), "取代必须指明取代者");
        anyhow::ensure!(!reason.trim().is_empty(), "取代必须给出理由");
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE work_ledger SET status = 'superseded', superseded_by = ?2, close_reason = ?3
             WHERE id = ?1 AND status = 'active'",
            params![id, by, reason],
        )?;
        anyhow::ensure!(n > 0, "账本条目不存在或已不在活跃态: {id}");
        Ok(())
    }
}
