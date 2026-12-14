//! Store：`trash_items` 回收区登记与恢复标记。

use super::*;
use anyhow::Result;
use rusqlite::params;

impl Store {
    /// 回收区登记（文件移动后调用；`stored_path` 为空表示源文件已不存在）。
    pub fn insert_trash_item(&self, item: TrashItemInput<'_>) -> Result<String> {
        let TrashItemInput {
            session_id,
            project_id,
            original_path,
            stored_path,
            kind,
            size,
            hash,
            expires_at,
            approval,
            asset_id,
        } = item;

        let id = uuid::Uuid::new_v4().to_string();
        let conn = self.conn();
        conn.execute(
            "INSERT INTO trash_items(id, session_id, project_id, original_path, stored_path, kind,
                size, hash, deleted_at, expires_at, approval, asset_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                id,
                session_id,
                project_id,
                original_path,
                stored_path,
                kind,
                size,
                hash,
                now_ms(),
                expires_at,
                approval,
                asset_id
            ],
        )?;
        Ok(id)
    }

    pub fn mark_trash_restored(&self, id: &str) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "UPDATE trash_items SET restored_at = ?2 WHERE id = ?1",
            params![id, now_ms()],
        )?;
        Ok(())
    }
}
