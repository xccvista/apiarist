//! Store 领域方法：changes。

use super::*;
use anyhow::Result;
use chrono::Utc;
use rusqlite::params;
use serde_json::json;
use std::path::Path;

impl Store {
    /// 单文件正文截断到 256KB（按字符边界），返回 (文本, 是否截断)。
    pub(super) fn truncate_change_text(text: &str) -> (String, bool) {
        const MAX: usize = 256 * 1024;
        if text.len() <= MAX {
            return (text.to_string(), false);
        }
        let mut end = MAX;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        (text[..end].to_string(), true)
    }

    /// 记录一次单文件变更；增删行数在截断前计算，正文截断后入库。
    pub fn record_change_set(&self, change: ChangeSetInput<'_>) -> Result<String> {
        let ChangeSetInput {
            session_id,
            project_id,
            task_id,
            path,
            kind,
            hash_before,
            hash_after,
            before_text,
            after_text,
        } = change;

        anyhow::ensure!(
            matches!(kind, "create" | "modify" | "delete"),
            "变更类型必须是 create / modify / delete"
        );
        let (additions, deletions) = crate::diff::counts(before_text, after_text);
        let (before_text, before_truncated) = match before_text {
            Some(t) => {
                let (s, tr) = Self::truncate_change_text(t);
                (Some(s), tr)
            }
            None => (None, false),
        };
        let (after_text, after_truncated) = match after_text {
            Some(t) => {
                let (s, tr) = Self::truncate_change_text(t);
                (Some(s), tr)
            }
            None => (None, false),
        };
        let truncated = before_truncated || after_truncated;
        let bytes = after_text.as_ref().map(|t| t.len() as i64).unwrap_or(0);
        let dir = Path::new(path)
            .parent()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        let id = uuid::Uuid::new_v4().to_string();
        let created_at = Utc::now().timestamp_millis();
        let conn = self.conn();
        conn.execute(
            "INSERT INTO change_sets(id, project_id, session_id, task_id, path, dir, kind,
                hash_before, hash_after, additions, deletions, bytes, truncated, created_at,
                before_text, after_text)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                id,
                project_id,
                session_id,
                task_id,
                path,
                dir,
                kind,
                hash_before,
                hash_after,
                additions as i64,
                deletions as i64,
                bytes,
                if truncated { 1i64 } else { 0i64 },
                created_at,
                before_text,
                after_text,
            ],
        )?;
        conn.execute(
            "INSERT OR IGNORE INTO change_reviews(session_id, dir, state) VALUES (?1, ?2, 'pending')",
            params![session_id, dir],
        )?;
        Ok(id)
    }

    pub fn list_change_sets(
        &self,
        session_id: &str,
        dir: Option<&str>,
        limit: i64,
        before: Option<i64>,
    ) -> Result<Vec<ChangeSetRow>> {
        let limit = limit.clamp(1, 500);
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, project_id, session_id, task_id, path, dir, kind,
                    hash_before, hash_after, additions, deletions, bytes, truncated, created_at,
                    NULL AS before_text, NULL AS after_text
             FROM change_sets
             WHERE session_id = ?1
               AND (?2 IS NULL OR dir = ?2)
               AND (?3 IS NULL OR created_at < ?3)
             ORDER BY created_at DESC, id DESC
             LIMIT ?4",
        )?;
        let rows = stmt.query_map(
            params![session_id, dir, before, limit],
            Self::map_change_set_row,
        )?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn get_change_set(&self, id: &str) -> Result<Option<ChangeSetRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, project_id, session_id, task_id, path, dir, kind,
                    hash_before, hash_after, additions, deletions, bytes, truncated, created_at,
                    before_text, after_text
             FROM change_sets WHERE id = ?1",
        )?;
        let row = stmt
            .query_map(params![id], Self::map_change_set_row)?
            .next()
            .transpose()?;
        Ok(row)
    }

    pub fn change_set_summary(&self, session_id: &str) -> Result<Vec<serde_json::Value>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT cs.dir,
                    COUNT(cs.id),
                    COALESCE(SUM(cs.additions), 0),
                    COALESCE(SUM(cs.deletions), 0),
                    COALESCE(cr.state, 'pending')
             FROM change_sets cs
             LEFT JOIN change_reviews cr
               ON cr.session_id = cs.session_id AND cr.dir = cs.dir
             WHERE cs.session_id = ?1
             GROUP BY cs.dir
             ORDER BY cs.dir ASC",
        )?;
        let rows = stmt.query_map(params![session_id], |r| {
            Ok(json!({
                "dir": r.get::<_, String>(0)?,
                "files": r.get::<_, i64>(1)?,
                "additions": r.get::<_, i64>(2)?,
                "deletions": r.get::<_, i64>(3)?,
                "state": r.get::<_, String>(4)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn set_change_review(&self, session_id: &str, dir: &str, decision: &str) -> Result<()> {
        anyhow::ensure!(
            decision == "approved" || decision == "rejected",
            "invalid change review decision: {decision}"
        );
        let conn = self.conn();
        conn.execute(
            "INSERT INTO change_reviews(session_id, dir, state, decided_at) VALUES (?1,?2,?3,?4)
             ON CONFLICT(session_id, dir) DO UPDATE SET state=excluded.state, decided_at=excluded.decided_at",
            params![session_id, dir, decision, now_ms()],
        )?;
        Ok(())
    }

    pub fn pending_review_dirs(&self, session_id: &str) -> Result<Vec<String>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT dir FROM change_reviews WHERE session_id=?1 AND state='pending' ORDER BY dir",
        )?;
        let rows = stmt.query_map(params![session_id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}
