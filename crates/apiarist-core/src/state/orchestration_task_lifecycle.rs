//! Store 领域方法：orchestration。

use super::*;
use anyhow::Result;
use rusqlite::{params, OptionalExtension};

impl Store {
    /// 心跳：续租约、清阶梯；`awaiting`（等授权）也由调度器续租（15 §5）。
    pub fn task_heartbeat(&self, id: &str, lease_until: i64) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET lease_until = ?2, watchdog = 'normal', updated_at = ?3
             WHERE id = ?1 AND status IN ('running','awaiting','verifying')",
            params![id, lease_until, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// 进程内 worker 接管期间挂起进度预算（NULL = 不扣减）；任务终态时统一清空。
    pub fn suspend_task_budget(&self, id: &str) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET budget_remaining_ms = NULL, updated_at = ?2
             WHERE id = ?1 AND status = 'running'",
            params![id, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// 进入 / 退出「等待授权」：预算挂起为 NULL（∞），租约由调度器续期。
    pub fn set_task_awaiting(&self, id: &str) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET status = 'awaiting', budget_remaining_ms = NULL, updated_at = ?2
             WHERE id = ?1 AND status = 'running'",
            params![id, now_ms()],
        )?;
        Ok(n > 0)
    }

    pub fn resume_task(&self, id: &str, budget_ms: i64) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET status = 'running', budget_remaining_ms = ?2, updated_at = ?3
             WHERE id = ?1 AND status = 'awaiting'",
            params![id, budget_ms, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// 终态吸收：只有非终态能进入终态；迟到/重复完成返回 false。
    /// `skipped` 由调度器传播写入（D4，`mark_skipped`），同为终态——迟到的 worker
    /// 完成不得把它翻回来。
    pub fn finish_task(&self, id: &str, status: &str, verdict: Option<&str>) -> Result<bool> {
        anyhow::ensure!(
            matches!(status, "verified" | "failed" | "cancelled"),
            "非法终态: {status}"
        );
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET status = ?2, verdict = ?3, lease_until = NULL,
                    budget_remaining_ms = NULL, updated_at = ?4
             WHERE id = ?1 AND status NOT IN ('verified','failed','cancelled','skipped')",
            params![id, status, verdict, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// 项目内裁决计数：(verified, failed)；阶段推进按此只读派生（FR-IND-38）。
    pub fn count_task_verdicts(&self, project_id: &str) -> Result<(i64, i64)> {
        let conn = self.conn();
        let verified: i64 = conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE project_id = ?1 AND verdict = 'verified'",
            params![project_id],
            |r| r.get(0),
        )?;
        let failed: i64 = conn.query_row(
            "SELECT COUNT(*) FROM tasks WHERE project_id = ?1 AND verdict = 'failed'",
            params![project_id],
            |r| r.get(0),
        )?;
        Ok((verified, failed))
    }

    /// 追加产物；失败也保留。返回追加后的任务状态（终态时调用方写 `late_artifact`）。
    pub fn append_task_artifact(
        &self,
        id: &str,
        artifact: &serde_json::Value,
    ) -> Result<Option<String>> {
        let conn = self.conn();
        let current: Option<Option<String>> = conn
            .query_row(
                "SELECT artifacts_json FROM tasks WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        let Some(current) = current else {
            return Ok(None);
        };
        let mut list = current
            .and_then(|s| serde_json::from_str::<Vec<serde_json::Value>>(&s).ok())
            .unwrap_or_default();
        list.push(artifact.clone());
        conn.execute(
            "UPDATE tasks SET artifacts_json = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, serde_json::to_string(&list)?, now_ms()],
        )?;
        let status: String =
            conn.query_row("SELECT status FROM tasks WHERE id = ?1", params![id], |r| {
                r.get(0)
            })?;
        Ok(Some(status))
    }

    // ---------- 编排：事件与 outbox ----------

    /// 全局最大事件序号；调度器重启后从这里开始观察新事件，避免重复合并旧日志。
    pub fn max_task_event_seq(&self) -> Result<i64> {
        let conn = self.conn();
        let n: Option<i64> =
            conn.query_row("SELECT MAX(seq) FROM task_events", [], |r| r.get(0))?;
        Ok(n.unwrap_or(0))
    }

    /// `(after, until]` 区间的事件（完整行），供合并窗口计数与单次语义核对。
    pub fn task_events_between(&self, after: i64, until: i64) -> Result<Vec<TaskEventRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT seq, project_id, scope_id, task_id, type, category, message, payload_json, at
             FROM task_events WHERE seq > ?1 AND seq <= ?2 ORDER BY seq ASC",
        )?;
        let rows = stmt
            .query_map(params![after, until], |r| {
                Ok(TaskEventRow {
                    seq: r.get(0)?,
                    project_id: r.get(1)?,
                    scope_id: r.get(2)?,
                    task_id: r.get(3)?,
                    kind: r.get(4)?,
                    category: r.get(5)?,
                    message: r.get(6)?,
                    payload: r
                        .get::<_, Option<String>>(7)?
                        .and_then(|s| serde_json::from_str(&s).ok()),
                    at: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// C4：幂等键是否已登记（task_events 的 dedupe_key）。
    /// 供收敛路径在落产物/事件前做幂等判定，避免重复受理。
    pub fn task_event_exists(&self, dedupe_key: &str) -> Result<bool> {
        let conn = self.conn();
        let n: i64 = conn.query_row(
            "SELECT COUNT(*) FROM task_events WHERE dedupe_key = ?1",
            params![dedupe_key],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// 追加事件（只追加）。返回 `None` 表示 `dedupe_key` 已存在（幂等丢弃）。
    /// 同一事务内写入 outbox，保证「终态 + 事件 + 待投递」原子提交（15 §7.3）。
    pub fn append_task_event(&self, event: TaskEventInput<'_>) -> Result<Option<i64>> {
        let TaskEventInput {
            project_id,
            scope_id,
            task_id,
            kind,
            category,
            message,
            payload,
            dedupe_key,
        } = event;

        anyhow::ensure!(
            EVENT_CATEGORIES.contains(&category),
            "非法事件分类: {category}"
        );
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if let Some(key) = dedupe_key {
            let exists: i64 = tx.query_row(
                "SELECT COUNT(*) FROM task_events WHERE dedupe_key = ?1",
                params![key],
                |r| r.get(0),
            )?;
            if exists > 0 {
                return Ok(None);
            }
        }
        let at = now_ms();
        tx.execute(
            "INSERT INTO task_events(project_id, scope_id, task_id, type, category, message,
                                     payload_json, dedupe_key, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                project_id,
                scope_id,
                task_id,
                kind,
                category,
                message,
                payload.map(|p| p.to_string()),
                dedupe_key,
                at
            ],
        )?;
        let seq = tx.last_insert_rowid();
        let envelope = serde_json::json!({
            "seq": seq,
            "projectId": project_id,
            "scopeId": scope_id,
            "taskId": task_id,
            "type": kind,
            "category": category,
            "message": message,
            "payload": payload,
            "at": at,
        });
        tx.execute(
            "INSERT INTO outbox(id, project_id, topic, payload_json, attempts, next_attempt_at,
                                delivered_at, created_at)
             VALUES (?1, ?2, 'task.event', ?3, 0, ?4, NULL, ?4)",
            params![
                uuid::Uuid::new_v4().to_string(),
                project_id,
                envelope.to_string(),
                at
            ],
        )?;
        tx.commit()?;
        Ok(Some(seq))
    }

    pub fn list_task_events(&self, project_id: &str, limit: i64) -> Result<Vec<TaskEventRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT seq, project_id, scope_id, task_id, type, category, message, payload_json, at
             FROM task_events WHERE project_id = ?1 ORDER BY seq DESC LIMIT ?2",
        )?;
        let mut rows = stmt
            .query_map(params![project_id, limit.max(1)], map_event_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.reverse();
        Ok(rows)
    }

    pub fn list_task_events_filtered(
        &self,
        project_id: &str,
        limit: i64,
        category: Option<&str>,
    ) -> Result<Vec<TaskEventRow>> {
        let Some(category) = category else {
            return self.list_task_events(project_id, limit);
        };
        anyhow::ensure!(
            EVENT_CATEGORIES.contains(&category),
            "非法事件分类: {category}"
        );
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT seq, project_id, scope_id, task_id, type, category, message, payload_json, at
             FROM task_events WHERE project_id = ?1 AND category = ?3 ORDER BY seq DESC LIMIT ?2",
        )?;
        let mut rows = stmt
            .query_map(params![project_id, limit.max(1), category], map_event_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows.reverse();
        Ok(rows)
    }
}

fn map_event_row(r: &rusqlite::Row) -> rusqlite::Result<TaskEventRow> {
    Ok(TaskEventRow {
        seq: r.get(0)?,
        project_id: r.get(1)?,
        scope_id: r.get(2)?,
        task_id: r.get(3)?,
        kind: r.get(4)?,
        category: r.get(5)?,
        message: r.get(6)?,
        payload: r
            .get::<_, Option<String>>(7)?
            .and_then(|s| serde_json::from_str(&s).ok()),
        at: r.get(8)?,
    })
}
