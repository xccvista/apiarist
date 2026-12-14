//! Store 领域方法：sessions。

use super::*;
use crate::state::sessions_records::{map_session_row, SESSION_COLUMNS};
use crate::state::MessageInput;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;

impl Store {
    pub(super) fn list_sessions_filtered(
        &self,
        project_id: Option<&str>,
    ) -> Result<Vec<SessionRow>> {
        let conn = self.conn();
        let sql = format!(
            "SELECT {SESSION_COLUMNS} FROM sessions s
             WHERE (?1 IS NULL OR s.project_id = ?1)
             ORDER BY s.updated_at DESC, s.id DESC"
        );
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(params![project_id], map_session_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn rename_session(&self, id: &str, name: &str) -> Result<()> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE sessions SET name = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, name, Utc::now().to_rfc3339()],
        )?;
        anyhow::ensure!(n > 0, "会话不存在: {id}");
        Ok(())
    }

    pub fn set_session_model(&self, id: &str, provider_ref: &str, model: &str) -> Result<()> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE sessions SET provider_ref = ?2, model = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, provider_ref, model, Utc::now().to_rfc3339()],
        )?;
        anyhow::ensure!(n > 0, "会话不存在: {id}");
        Ok(())
    }

    /// 绑定/改绑会话工作目录（绝对路径）。
    pub fn set_session_working_dir(&self, id: &str, working_dir: &str) -> Result<()> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE sessions SET working_dir = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, working_dir, Utc::now().to_rfc3339()],
        )?;
        anyhow::ensure!(n > 0, "会话不存在: {id}");
        Ok(())
    }

    /// 结束会话：只标记，不删除任何内容（V0 无资产，但同样不删消息）。
    pub fn close_session(&self, id: &str) -> Result<()> {
        let conn = self.conn();
        let now = Utc::now().to_rfc3339();
        let n = conn.execute(
            "UPDATE sessions SET status = 'ended', ended_at = ?2, updated_at = ?2 WHERE id = ?1",
            params![id, now],
        )?;
        anyhow::ensure!(n > 0, "会话不存在: {id}");
        Ok(())
    }

    /// 恢复已结束会话（FR-SESS-27 的最小实现：改回 active，历史与目录原样保留）。
    ///
    /// # Errors
    ///
    /// - 会话不存在（`会话不存在: {id}`）；
    /// - 更新失败。
    pub fn reopen_session(&self, id: &str) -> Result<()> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE sessions SET status = 'active', ended_at = NULL, updated_at = ?2 WHERE id = ?1",
            params![id, Utc::now().to_rfc3339()],
        )?;
        anyhow::ensure!(n > 0, "会话不存在: {id}");
        Ok(())
    }

    /// 会话归属项目（v6）。
    pub fn set_session_project(&self, id: &str, project_id: &str) -> Result<()> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE sessions SET project_id = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, project_id, Utc::now().to_rfc3339()],
        )?;
        anyhow::ensure!(n > 0, "会话不存在: {id}");
        Ok(())
    }

    /// 删除会话及其全部消息（用户显式删除，不可恢复）。返回会话是否存在。
    ///
    /// # Errors
    ///
    /// - 事务中任一步失败（删除消息 / 授权 / 级联表 / 会话本身）——整体回滚，
    ///   不会只删一半。返回 `Ok(false)` 表示该 id 本就不存在，非错误。
    pub fn delete_session(&self, id: &str) -> Result<bool> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM messages WHERE session_id = ?1", params![id])?;
        // 授权记忆随会话生命周期（ADR 0013 D2）：会话删除不留凭证。
        tx.execute(
            "DELETE FROM permission_grants WHERE session_id = ?1",
            params![id],
        )?;
        // v15：会话私有事实全部级联清理（待审批 / 参数覆盖 / 草稿）；
        // v32：覆盖快照台账同生命周期清理（D3）。
        for table in [
            "permission_requests",
            "session_overrides",
            "session_drafts",
            "file_snapshots",
        ] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE session_id = ?1"),
                params![id],
            )?;
        }
        let n = tx.execute("DELETE FROM sessions WHERE id = ?1", params![id])?;
        tx.commit()?;
        Ok(n > 0)
    }

    // ---------- messages ----------

    pub fn add_message(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        usage: Option<&serde_json::Value>,
    ) -> Result<i64> {
        self.add_message_with_reasoning(session_id, role, content, usage, None)
    }

    /// 落库一条消息；`reasoning` 为该消息的思考过程（可为空）。
    pub fn add_message_with_reasoning(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        usage: Option<&serde_json::Value>,
        reasoning: Option<&str>,
    ) -> Result<i64> {
        self.add_message_full(session_id, role, content, usage, reasoning, None)
    }

    /// 落库一条消息（完整形态）；`tool_json` 为工具元数据（assistant 的 toolCalls / tool 结果行）。
    pub fn add_message_full(
        &self,
        session_id: &str,
        role: &str,
        content: &str,
        usage: Option<&serde_json::Value>,
        reasoning: Option<&str>,
        tool_json: Option<&serde_json::Value>,
    ) -> Result<i64> {
        self.add_message_typed(MessageInput {
            session_id,
            role,
            content,
            usage,
            reasoning,
            tool_json,
            kind: "text",
            dedup_key: None,
        })
    }

    /// 清空会话消息（/clear 命令）。返回删除条数。
    pub fn clear_messages(&self, session_id: &str) -> Result<usize> {
        let conn = self.conn();
        let n = conn.execute(
            "DELETE FROM messages WHERE session_id = ?1",
            params![session_id],
        )?;
        conn.execute(
            "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
            params![session_id, Utc::now().to_rfc3339()],
        )?;
        Ok(n)
    }

    pub fn list_messages(&self, session_id: &str, limit: Option<i64>) -> Result<Vec<MessageRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, role, content, reasoning, usage_json, created_at, tool_json, kind
             FROM messages WHERE session_id = ?1 ORDER BY id ASC LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![session_id, limit.unwrap_or(i64::MAX)], |r| {
                Ok(MessageRow {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    role: r.get(2)?,
                    content: r.get(3)?,
                    reasoning: r.get(4)?,
                    usage: r
                        .get::<_, Option<String>>(5)?
                        .and_then(|s| serde_json::from_str(&s).ok()),
                    created_at: r.get(6)?,
                    tool_json: r
                        .get::<_, Option<String>>(7)?
                        .and_then(|s| serde_json::from_str(&s).ok()),
                    kind: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 压缩会话历史（/compact 命令）：删除全部消息，写入一条摘要（user 角色，
    /// 这样下一轮上下文 = system + 摘要，模型能接上话头）。返回 (原条数, 摘要字数)。
    ///
    /// C2（v30）：摘要行也走统一写入语义——`revision` 从 1 起（清空后新会话段），
    /// 不再有「旁路写入不带版本号」的裂缝。
    pub fn replace_with_summary(&self, session_id: &str, summary: &str) -> Result<(usize, usize)> {
        let mut conn = self.conn();
        let now = Utc::now().to_rfc3339();
        let tx = conn.transaction()?;
        let n = tx.execute(
            "DELETE FROM messages WHERE session_id = ?1",
            params![session_id],
        )?;
        // v32（D3）：压缩后 revision 从 1 重开，旧快照的锚点全部失效——
        // 同事务清空，防止回滚把「新会话段」的文件还原成压缩前的旧内容。
        tx.execute(
            "DELETE FROM file_snapshots WHERE session_id = ?1",
            params![session_id],
        )?;
        let content = format!("[前文摘要] 以下是本会话更早对话的压缩摘要：\n{summary}");
        tx.execute(
            "INSERT INTO messages(session_id, role, content, kind, created_at, revision)
             VALUES (?1, 'user', ?2, 'summary', ?3, 1)",
            params![session_id, content, now],
        )?;
        tx.execute(
            "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
            params![session_id, now],
        )?;
        tx.commit()?;
        Ok((n, summary.chars().count()))
    }
}
