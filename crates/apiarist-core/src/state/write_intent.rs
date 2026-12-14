//! Store 领域方法：write_intent。

use super::*;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};

// 文件工具和资产表可能分别传入普通与扩展路径。逻辑键（如 knowledge://）保持原样。
#[cfg(windows)]
fn intent_key(path: &str) -> String {
    if std::path::Path::new(path).is_absolute() {
        crate::permission::windows_path_key(path)
    } else {
        path.to_owned()
    }
}

impl Store {
    /// 回收过期写意图：带 lease 的以 `lease_until` 为准；无 lease 的短写按
    /// [`WRITE_INTENT_STALE_MS`] 空闲回收，覆盖进程在 claim 后崩溃的情况。
    pub fn reclaim_write_intents(&self) -> Result<usize> {
        let now = now_ms();
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE write_intents SET state = 'aborted', updated_at = ?1
             WHERE (state = 'pending'
                    AND ((lease_until IS NOT NULL AND lease_until <= ?1)
                         OR (lease_until IS NULL AND updated_at <= ?2)))
                OR (state = 'queued' AND updated_at <= ?3)",
            params![
                now,
                now - WRITE_INTENT_STALE_MS,
                now - WRITE_INTENT_QUEUE_STALE_MS
            ],
        )?;
        Ok(n)
    }

    /// 申请某个共享路径的写意图（文件级单写者，冲突进 FIFO 队列）。
    ///
    /// - 同会话已有 pending 意图：续期（幂等），返回同一行；
    /// - 其他会话持有且未过期：登记排队并返回 [`WriteIntentClaim::Conflict`]（带队列位置），
    ///   调用方必须拒绝本次写入；释放后重试即按 FIFO 获准；
    /// - 无持有者：若队头是本会话则提升为 pending，否则插入 pending 意图。
    pub fn claim_write_intent(
        &self,
        session_id: &str,
        path: &str,
        baseline_hash: Option<&str>,
        lease_until: Option<i64>,
    ) -> Result<WriteIntentClaim> {
        #[cfg(windows)]
        let path = intent_key(path);
        #[cfg(windows)]
        let path = path.as_str();
        self.reclaim_write_intents()?;
        let now = now_ms();
        let conn = self.conn();
        let existing: Option<WriteIntentRow> = conn
            .query_row(
                &format!(
                    "{WRITE_INTENT_SELECT} WHERE path = ?1 AND state = 'pending'
                     ORDER BY created_at LIMIT 1"
                ),
                params![path],
                write_intent_from_row,
            )
            .optional()?;
        if let Some(row) = existing {
            if row.session_id == session_id {
                conn.execute(
                    "UPDATE write_intents
                     SET updated_at = ?2, lease_until = IFNULL(?3, lease_until)
                     WHERE id = ?1",
                    params![row.id, now, lease_until],
                )?;
                // 已获准的会话不再占队列位置。
                conn.execute(
                    "DELETE FROM write_intents WHERE path = ?1 AND session_id = ?2 AND state = 'queued'",
                    params![path, session_id],
                )?;
                let refreshed = conn.query_row(
                    &format!("{WRITE_INTENT_SELECT} WHERE id = ?1"),
                    params![row.id],
                    write_intent_from_row,
                )?;
                return Ok(WriteIntentClaim::Granted(refreshed));
            }
            let (queued_id, position) =
                enqueue_locked(&conn, session_id, path, baseline_hash, now)?;
            return Ok(WriteIntentClaim::Conflict {
                intent_id: row.id,
                holder_session: row.session_id,
                lease_until: row.lease_until,
                queue_position: position,
                queued_intent_id: Some(queued_id),
            });
        }
        // 无持有者：只有队头会话可以在重试时提升，避免空占位阻塞其他会话。
        let head: Option<String> = conn
            .query_row(
                "SELECT session_id FROM write_intents WHERE path = ?1 AND state = 'queued'
                 ORDER BY rowid ASC LIMIT 1",
                params![path],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(head_session) = head {
            if head_session != session_id {
                let (queued_id, position) =
                    enqueue_locked(&conn, session_id, path, baseline_hash, now)?;
                return Ok(WriteIntentClaim::Conflict {
                    intent_id: queued_id,
                    holder_session: head_session,
                    lease_until: None,
                    queue_position: position,
                    queued_intent_id: None,
                });
            }
            let promoted: WriteIntentRow = conn.query_row(
                &format!(
                    "{WRITE_INTENT_SELECT} WHERE path = ?1 AND session_id = ?2 AND state = 'queued'
                     ORDER BY rowid ASC LIMIT 1"
                ),
                params![path, session_id],
                write_intent_from_row,
            )?;
            conn.execute(
                "UPDATE write_intents
                 SET state = 'pending', baseline_hash = IFNULL(?2, baseline_hash),
                     lease_until = ?3, updated_at = ?4
                 WHERE id = ?1",
                params![promoted.id, baseline_hash, lease_until, now],
            )?;
            let refreshed = conn.query_row(
                &format!("{WRITE_INTENT_SELECT} WHERE id = ?1"),
                params![promoted.id],
                write_intent_from_row,
            )?;
            return Ok(WriteIntentClaim::Granted(refreshed));
        }
        let id = uuid::Uuid::new_v4().to_string();
        conn.execute(
            "INSERT INTO write_intents(id, session_id, path, state, baseline_hash, lease_until,
                created_at, updated_at)
             VALUES (?1, ?2, ?3, 'pending', ?4, ?5, ?6, ?6)",
            params![id, session_id, path, baseline_hash, lease_until, now],
        )?;
        let row = conn.query_row(
            &format!("{WRITE_INTENT_SELECT} WHERE id = ?1"),
            params![id],
            write_intent_from_row,
        )?;
        Ok(WriteIntentClaim::Granted(row))
    }

    /// 长任务显式升级 lease：只允许本会话仍处于 pending 的意图。
    /// `lease_ms` 夹紧到 [5s, 10min]；返回 false 表示意图已提交 / 回收 / 不属于该会话。
    pub fn upgrade_write_intent(&self, id: &str, session_id: &str, lease_ms: i64) -> Result<bool> {
        let lease_ms = lease_ms.clamp(WRITE_INTENT_MIN_LEASE_MS, WRITE_INTENT_MAX_LEASE_MS);
        let now = now_ms();
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE write_intents SET lease_until = ?3, updated_at = ?4
             WHERE id = ?1 AND session_id = ?2 AND state = 'pending'",
            params![id, session_id, now + lease_ms, now],
        )?;
        Ok(n > 0)
    }

    /// 提交：`pending → committed`；返回 false 表示已被回收或已提交。
    pub fn commit_write_intent(&self, id: &str) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE write_intents SET state = 'committed', updated_at = ?2
             WHERE id = ?1 AND state = 'pending'",
            params![id, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// 放弃：`pending → aborted`（写失败 / 取消时释放路径）。
    pub fn abort_write_intent(&self, id: &str) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE write_intents SET state = 'aborted', updated_at = ?2
             WHERE id = ?1 AND state = 'pending'",
            params![id, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// 查询意图（按路径 / 状态过滤），用于排查与验收。
    pub fn list_write_intents(
        &self,
        path: Option<&str>,
        state: Option<&str>,
        limit: i64,
    ) -> Result<Vec<WriteIntentRow>> {
        #[cfg(windows)]
        let path = path.map(intent_key);
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "{WRITE_INTENT_SELECT}
             WHERE (?1 IS NULL OR path = ?1)
               AND (?2 IS NULL OR state = ?2)
             ORDER BY created_at DESC LIMIT ?3"
        ))?;
        let rows = stmt
            .query_map(params![path, state, limit], write_intent_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    // ---------- settings（可调项；默认值不预填，读取方自行兜底）----------
}
