//! `Store` 的 messages 版本号面（C2，v30）：写入即赋 per-session 单调
//! `revision` + 写后回读校验 + 按水位增量回读。从 `sessions_messages.rs`
//! 拆出以保持单文件 < 300 行；`impl Store` 兄弟模块可直接访问私有字段。

use super::{MessageInput, MessageRow, Result, Store};
use rusqlite::{params, OptionalExtension};

impl Store {
    /// 落库一条带类型的消息（v8）。`kind` 取 `text|system|approval|plan|summary`。
    /// 各类消息共用同一入口，参数即消息表列的 1:1 映射，不再拆结构体。
    /// 带 `dedup_key` 的消息幂等落库：同键重复插入返回 `Ok(0)`（v20 部分唯一索引）。
    ///
    /// C2（v30）：写入即赋 per-session 单调 `revision`，并在同一连接上**回读校验**
    /// ——「落库即可信」：读不回即显式失败，不静默吞掉（下游增量同步以 revision
    /// 为锚点，写后读不回会让锚点失效）。
    pub fn add_message_typed(&self, msg: MessageInput<'_>) -> Result<i64> {
        let MessageInput {
            session_id,
            role,
            content,
            usage,
            reasoning,
            tool_json,
            kind,
            dedup_key,
        } = msg;
        let now = chrono::Utc::now().to_rfc3339();
        let conn = self.conn();
        let n = conn.execute(
            "INSERT OR IGNORE INTO messages(session_id, role, content, usage_json, reasoning, tool_json, kind, dedup_key, created_at, revision)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9,
                     COALESCE((SELECT MAX(revision) FROM messages WHERE session_id = ?1), 0) + 1)",
            params![
                session_id,
                role,
                content,
                usage.map(|u| u.to_string()),
                reasoning,
                tool_json.map(|t| t.to_string()),
                kind,
                dedup_key,
                now
            ],
        )?;
        if n == 0 {
            // 幂等命中：卡片已在库里，不重复移动会话顺序。
            return Ok(0);
        }
        conn.execute(
            "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
            params![session_id, now],
        )?;
        let id = conn.last_insert_rowid();
        // 写后回读校验（C2）：行读不回即显式失败。
        let read_back: Option<i64> = conn
            .query_row(
                "SELECT revision FROM messages WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        anyhow::ensure!(
            read_back.is_some(),
            "消息写入后读不回（id={id}）：历史提交不可信，拒绝静默"
        );
        Ok(id)
    }

    /// 按 revision 增量回读（C2）：返回 `revision > after` 的消息（升序）。
    /// 下游视图以本方法为增量同步锚点；`limit` 缺省不限。
    pub fn list_messages_after(
        &self,
        session_id: &str,
        after: i64,
        limit: Option<i64>,
    ) -> Result<Vec<MessageRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, role, content, reasoning, usage_json, created_at, tool_json, kind
             FROM messages WHERE session_id = ?1 AND COALESCE(revision, 0) > ?2
             ORDER BY revision ASC LIMIT ?3",
        )?;
        let rows = stmt
            .query_map(params![session_id, after, limit.unwrap_or(i64::MAX)], |r| {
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
}
