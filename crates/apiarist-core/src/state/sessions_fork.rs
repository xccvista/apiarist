//! Store 领域方法：会话分叉（D3 /fork）。
//!
//! 分叉 = 把源会话的消息前缀原样复制进一个新会话（保留 revision 与
//! created_at），两边此后各自独立演进。只复制消息；任务清单、覆盖快照
//! 台账等会话私有事实不随分叉走（MVP 裁定，后续按需补）。

use super::*;
use anyhow::Result;
use rusqlite::params;

impl Store {
    /// 用户消息的 revision 清单（升序）：`/fork <编号>` 的编号依据。
    pub fn user_message_revisions(&self, session_id: &str) -> Result<Vec<i64>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT revision FROM messages
             WHERE session_id = ?1 AND role = 'user' AND revision IS NOT NULL
             ORDER BY revision ASC",
        )?;
        let rows = stmt
            .query_map(params![session_id], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 把 `from` 会话的消息前缀复制进 `to` 会话，返回复制条数。
    ///
    /// - `upto_revision = None` 全量复制；`Some(r)` 只复制到 `revision <= r`；
    /// - `revision` 与 `created_at` 原样保留——per-session revision 各自独立，
    ///   分叉会话的下一条消息从复制来的最大 revision 继续编号；
    /// - `dedup_key` **不复制**：幂等键是会话私有事实（v20 部分唯一索引是全局的），
    ///   跨会话携带会撞索引；分叉出来的是历史快照，不参与幂等去重。
    pub fn copy_messages_prefix(
        &self,
        from: &str,
        to: &str,
        upto_revision: Option<i64>,
    ) -> Result<usize> {
        let conn = self.conn();
        let n = conn.execute(
            "INSERT INTO messages(session_id, role, content, usage_json, reasoning,
                    tool_json, kind, created_at, revision)
             SELECT ?2, role, content, usage_json, reasoning, tool_json, kind, created_at, revision
             FROM messages
             WHERE session_id = ?1 AND (?3 IS NULL OR COALESCE(revision, 0) <= ?3)
             ORDER BY id ASC",
            params![from, to, upto_revision],
        )?;
        Ok(n)
    }
}
