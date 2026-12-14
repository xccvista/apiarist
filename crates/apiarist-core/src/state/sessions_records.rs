//! Store 领域方法：sessions。

use super::*;
use anyhow::{Context, Result};
use chrono::Utc;
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use std::collections::HashMap;

/// 会话行的读投影列序：单条（`get_session`）与列表（`list_sessions_filtered`）
/// 两条读路径共用同一份。
///
/// 加列时只改一边的漂移在编译期看不出来——列序错位只会让某个字段悄悄装错值。
pub(super) const SESSION_COLUMNS: &str = "s.id, s.name, s.provider_ref, s.model,
        s.created_at, s.updated_at, s.ended_at, s.status,
        (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id),
        (SELECT m.content FROM messages m WHERE m.session_id = s.id ORDER BY m.id DESC LIMIT 1),
        s.working_dir, s.project_id, s.industry_rev,
        (SELECT COUNT(*) FROM assets a WHERE a.session_id = s.id AND a.state != 'deleted'),
        (SELECT COUNT(*) FROM messages m WHERE m.session_id = s.id
            AND m.role != 'user' AND (s.last_read_at IS NULL OR m.created_at > s.last_read_at)),
        s.kind";

/// [`SESSION_COLUMNS`] 的行映射：两处读路径必须用同一份，否则列序会漂。
pub(super) fn map_session_row(r: &rusqlite::Row) -> rusqlite::Result<SessionRow> {
    Ok(SessionRow {
        id: r.get(0)?,
        name: r.get(1)?,
        provider_ref: r.get(2)?,
        model: r.get(3)?,
        created_at: r.get(4)?,
        updated_at: r.get(5)?,
        ended_at: r.get(6)?,
        status: r.get(7)?,
        message_count: r.get(8)?,
        last_snippet: r.get(9)?,
        working_dir: r.get(10)?,
        project_id: r.get(11)?,
        industry_rev: r.get(12)?,
        asset_count: r.get(13)?,
        unread_count: r.get(14)?,
        kind: r.get(15)?,
    })
}

impl Store {
    /// 会话删除时级联清理（ADR 0013 D2）。
    pub fn delete_permission_grants_for_session(&self, session_id: &str) -> Result<usize> {
        let conn = self.conn();
        Ok(conn.execute(
            "DELETE FROM permission_grants WHERE session_id = ?1",
            params![session_id],
        )?)
    }

    // ---------- 客户端事件与游标（P0-2；批准事件不重放）----------

    pub fn session_override_get(&self, session_id: &str) -> Result<Value> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT temperature, reasoning_effort FROM session_overrides WHERE session_id = ?1",
                params![session_id],
                |r| Ok((r.get::<_, Option<f64>>(0)?, r.get::<_, Option<String>>(1)?)),
            )
            .optional()?;
        Ok(match row {
            Some((t, e)) => json!({ "temperature": t, "reasoningEffort": e }),
            None => json!({ "temperature": null, "reasoningEffort": null }),
        })
    }

    /// 更新会话级覆盖；`None` 表示清除该项（恢复默认）。
    pub fn session_override_set(
        &self,
        session_id: &str,
        temperature: Option<f64>,
        reasoning_effort: Option<&str>,
    ) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO session_overrides(session_id, temperature, reasoning_effort, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(session_id) DO UPDATE SET
                temperature = excluded.temperature,
                reasoning_effort = excluded.reasoning_effort,
                updated_at = excluded.updated_at",
            params![
                session_id,
                temperature,
                reasoning_effort,
                chrono::Utc::now().timestamp_millis()
            ],
        )?;
        Ok(())
    }

    pub fn delete_session_overrides(&self, session_id: &str) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "DELETE FROM session_overrides WHERE session_id = ?1",
            params![session_id],
        )?;
        Ok(())
    }

    // ---------- v15：视图草稿（由内核库托管，视图经 RPC 读写）----------

    pub fn session_draft_get(&self, session_id: &str) -> Result<String> {
        let conn = self.conn();
        let text: Option<String> = conn
            .query_row(
                "SELECT text FROM session_drafts WHERE session_id = ?1",
                params![session_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(text.unwrap_or_default())
    }

    /// 写入 / 清空草稿（空文本删除该行）。
    pub fn session_draft_set(&self, session_id: &str, text: &str) -> Result<()> {
        let conn = self.conn();
        if text.trim().is_empty() {
            conn.execute(
                "DELETE FROM session_drafts WHERE session_id = ?1",
                params![session_id],
            )?;
        } else {
            conn.execute(
                "INSERT INTO session_drafts(session_id, text, updated_at) VALUES (?1, ?2, ?3)
                 ON CONFLICT(session_id) DO UPDATE SET text = excluded.text, updated_at = excluded.updated_at",
                params![session_id, text, chrono::Utc::now().timestamp_millis()],
            )?;
        }
        Ok(())
    }

    pub fn session_draft_delete(&self, session_id: &str) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "DELETE FROM session_drafts WHERE session_id = ?1",
            params![session_id],
        )?;
        Ok(())
    }

    /// 启动时一次性加载全部草稿：sessionId → text。
    pub fn session_drafts_all(&self) -> Result<HashMap<String, String>> {
        let conn = self.conn();
        let mut stmt = conn.prepare("SELECT session_id, text FROM session_drafts")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<HashMap<_, _>>>()?)
    }

    // ---------- v15：MCP 工具定义指纹 ----------

    /// # Errors
    ///
    /// - `project_id` 传入且该项目状态为 `archived`（归档项目禁止新建会话，ADR 0014 D2）；
    /// - `kind` 不是 `main` / `worker`（v28 的 CHECK 约束）；
    /// - 落库失败。
    pub fn create_session(
        &self,
        name: &str,
        provider_ref: Option<&str>,
        model: Option<&str>,
        working_dir: Option<&str>,
        project_id: Option<&str>,
        kind: &str,
    ) -> Result<SessionRow> {
        let id = uuid::Uuid::new_v4().to_string();
        let now = Utc::now().to_rfc3339();
        {
            let conn = self.conn();
            if let Some(pid) = project_id {
                // 归档项目停止新建会话（ADR 0014 D2）。
                let status: Option<String> = conn
                    .query_row(
                        "SELECT status FROM projects WHERE id = ?1",
                        params![pid],
                        |r| r.get(0),
                    )
                    .optional()?;
                anyhow::ensure!(
                    status.as_deref() != Some("archived"),
                    "项目已归档，不能新建会话"
                );
            }
            conn.execute(
                "INSERT INTO sessions(id, name, provider_ref, model, working_dir, project_id,
                    industry_rev, created_at, updated_at, status, kind)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6,
                    (SELECT industry_rev FROM projects WHERE id = ?6), ?7, ?7, 'active', ?8)",
                params![
                    id,
                    name,
                    provider_ref,
                    model,
                    working_dir,
                    project_id,
                    now,
                    kind
                ],
            )?;
        }
        self.get_session(&id)?.context("会话写入后读不回")
    }

    pub fn get_session(&self, id: &str) -> Result<Option<SessionRow>> {
        let conn = self.conn();
        let sql = format!("SELECT {SESSION_COLUMNS} FROM sessions s WHERE s.id = ?1");
        let row = conn
            .query_row(&sql, params![id], map_session_row)
            .optional()?;
        Ok(row)
    }

    /// #130 已读游标：把「客户端上次打开该会话」的时刻写进 `last_read_at`。
    /// 只写游标，**不碰 `updated_at`**——否则每点一次会话都把它顶到列表最前。
    /// 未读口径是 `created_at > last_read_at`（严格大于）：同一秒内落库的消息算已读，
    /// 宁可少报一个红点，也不要在用户刚打开的会话上凭空多出一个。
    pub fn mark_session_read(&self, id: &str) -> Result<()> {
        let conn = self.conn();
        let now = Utc::now().to_rfc3339();
        let n = conn.execute(
            "UPDATE sessions SET last_read_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        anyhow::ensure!(n > 0, "会话不存在: {id}");
        Ok(())
    }

    pub fn session_auth_mode(&self, id: &str) -> Result<String> {
        let conn = self.conn();
        let mode: Option<String> = conn
            .query_row(
                "SELECT auth_mode FROM sessions WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(mode.unwrap_or_else(|| "memory".to_string()))
    }

    pub fn set_session_auth_mode(&self, id: &str, mode: &str) -> Result<()> {
        anyhow::ensure!(
            matches!(mode, "confirm" | "memory" | "auto"),
            "invalid auth_mode: {mode}"
        );
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE sessions SET auth_mode = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, mode, Utc::now().to_rfc3339()],
        )?;
        anyhow::ensure!(n > 0, "会话不存在");
        Ok(())
    }

    /// 会话显式升级行业修订（FR-IND-14）：只改会话固定修订，不动项目绑定。
    pub fn set_session_industry_rev(&self, id: &str, rev: i64) -> Result<()> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE sessions SET industry_rev = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, rev, Utc::now().to_rfc3339()],
        )?;
        anyhow::ensure!(n > 0, "会话不存在");
        Ok(())
    }

    pub fn list_sessions(&self) -> Result<Vec<SessionRow>> {
        self.list_sessions_filtered(None)
    }

    pub fn list_sessions_in_project(&self, project_id: &str) -> Result<Vec<SessionRow>> {
        self.list_sessions_filtered(Some(project_id))
    }
}
