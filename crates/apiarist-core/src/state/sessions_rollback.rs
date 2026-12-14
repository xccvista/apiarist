//! Store 领域方法：会话回滚（D3 /rewind，v32）。
//!
//! 两件事：覆盖快照的登记与台账读取（`file_snapshots`），以及按 revision
//! 的回滚切割（删消息后缀 + 同事务清快照）。文件还原本身在
//! `endpoint::session_rewind`——状态库只管账，不碰回收区文件。

use super::*;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde::Serialize;

/// 覆盖快照台账行（v32 `file_snapshots`）。
#[derive(Debug, Clone, Serialize)]
pub struct FileSnapshotRow {
    pub id: String,
    pub session_id: String,
    /// 登记时刻的 per-session 最大 revision（锚点，见 MIGRATION_V32 注记）。
    pub revision: i64,
    /// 被覆盖文件的绝对路径（还原目标）。
    pub path: String,
    /// 回收区里旧内容副本的绝对路径（还原来源）。
    pub snapshot_path: String,
    pub created_at: String,
}

/// 一个可回滚边界（用户消息）：revision 是锚点，content 供预览。
#[derive(Debug, Clone)]
pub struct RewindPoint {
    pub revision: i64,
    pub content: String,
    pub created_at: String,
}

impl Store {
    /// 登记一条覆盖快照（v32，D3）：revision 自取当前 per-session 最大值，
    /// 调用方不需要先查——锚点语义就是「登记那一刻」。
    pub fn record_file_snapshot(
        &self,
        session_id: &str,
        path: &str,
        snapshot_path: &str,
    ) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO file_snapshots(id, session_id, revision, path, snapshot_path, created_at)
             VALUES (?1, ?2,
                     COALESCE((SELECT MAX(revision) FROM messages WHERE session_id = ?2), 0),
                     ?3, ?4, ?5)",
            params![
                uuid::Uuid::new_v4().to_string(),
                session_id,
                path,
                snapshot_path,
                Utc::now().to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    /// 台账读取：`revision >= from_revision` 的快照，按 revision 降序——
    /// 回滚还原必须从新到旧消费（最早一条最后落地，才是覆盖前的原貌）。
    pub fn list_file_snapshots(
        &self,
        session_id: &str,
        from_revision: i64,
    ) -> Result<Vec<FileSnapshotRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, revision, path, snapshot_path, created_at
             FROM file_snapshots
             WHERE session_id = ?1 AND revision >= ?2
             ORDER BY revision DESC, id DESC",
        )?;
        let rows = stmt
            .query_map(params![session_id, from_revision], |r| {
                Ok(FileSnapshotRow {
                    id: r.get(0)?,
                    session_id: r.get(1)?,
                    revision: r.get(2)?,
                    path: r.get(3)?,
                    snapshot_path: r.get(4)?,
                    created_at: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 可回滚边界清单：用户消息（含 compact 摘要行，role='user'）按 revision 升序。
    pub fn rewind_points(&self, session_id: &str) -> Result<Vec<RewindPoint>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT revision, content, created_at FROM messages
             WHERE session_id = ?1 AND role = 'user' AND revision IS NOT NULL
             ORDER BY revision ASC",
        )?;
        let rows = stmt
            .query_map(params![session_id], |r| {
                Ok(RewindPoint {
                    revision: r.get(0)?,
                    content: r.get(1)?,
                    created_at: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 回滚切割（单事务）：删除 `revision >= target` 的全部消息，**并**同事务清掉
    /// 同区间的快照台账行（快照只对还在的消息有意义，留孤儿行会让下次回滚
    /// 重复还原）。返回删除的消息条数。
    pub fn delete_messages_from(&self, session_id: &str, target: i64) -> Result<usize> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let n = tx.execute(
            "DELETE FROM messages WHERE session_id = ?1 AND COALESCE(revision, 0) >= ?2",
            params![session_id, target],
        )?;
        tx.execute(
            "DELETE FROM file_snapshots WHERE session_id = ?1 AND revision >= ?2",
            params![session_id, target],
        )?;
        tx.execute(
            "UPDATE sessions SET updated_at = ?2 WHERE id = ?1",
            params![session_id, Utc::now().to_rfc3339()],
        )?;
        tx.commit()?;
        Ok(n)
    }
}
