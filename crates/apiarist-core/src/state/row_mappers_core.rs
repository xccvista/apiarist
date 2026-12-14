//! Store 内部辅助函数与行映射器。

use super::*;

pub(crate) fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}
pub(crate) fn map_scope_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ScopeRow> {
    Ok(ScopeRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        name: r.get(2)?,
        mode: r.get(3)?,
        join_semantics: r.get(4)?,
        status: r.get(5)?,
        max_tasks: r.get(6)?,
        concurrency: r.get(7)?,
        budget: r
            .get::<_, Option<String>>(8)?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(serde_json::Value::Null),
        source: r.get(9)?,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
        task_total: r.get(12)?,
        task_terminal: r.get(13)?,
        task_running: r.get(14)?,
        control_mode: r.get(15)?,
        notify_session: r.get(16)?,
        isolation: r.get(17)?,
    })
}
pub(crate) fn map_task_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<TaskRow> {
    let parse = |v: Option<String>| v.and_then(|s| serde_json::from_str(&s).ok());
    Ok(TaskRow {
        id: r.get(0)?,
        scope_id: r.get(1)?,
        project_id: r.get(2)?,
        epoch: r.get(3)?,
        title: r.get(4)?,
        model: r.get(5)?,
        kind: r.get(6)?,
        command: r.get(7)?,
        ask: parse(r.get(8)?),
        status: r.get(9)?,
        lease_until: r.get(10)?,
        budget_remaining_ms: r.get(11)?,
        watchdog: r.get(12)?,
        claim: parse(r.get(13)?),
        evidence: parse(r.get(14)?),
        verdict: r.get(15)?,
        artifacts: r.get::<_, Option<String>>(16)?.and_then(|s| {
            serde_json::from_str::<Vec<serde_json::Value>>(&s)
                .ok()
                .map(serde_json::Value::Array)
        }),
        parent_session_id: r.get(17)?,
        created_at: r.get(18)?,
        updated_at: r.get(19)?,
        role: r.get(20)?,
        description: r.get(21)?,
    })
}
pub(crate) fn asset_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AssetRow> {
    Ok(AssetRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        session_id: r.get(2)?,
        name: r.get(3)?,
        path: r.get(4)?,
        kind: r.get(5)?,
        state: r.get(6)?,
        purpose: r.get(7)?,
        size: r.get(8)?,
        content_hash: r.get(9)?,
        ref_count: r.get(10)?,
        origin: r.get(11)?,
        restorable: r.get::<_, i64>(12)? != 0,
        archived_at: r.get(13)?,
        deleted_at: r.get(14)?,
        purge_at: r.get(15)?,
        created_at: r.get(16)?,
        updated_at: r.get(17)?,
    })
}
pub(crate) fn pack_field(data: &serde_json::Value, key: &str) -> Result<String> {
    let v = data
        .get(key)
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| anyhow::anyhow!("行业包字段缺失或为空: {key}"))?;
    Ok(v.to_string())
}
pub(crate) fn pack_revision_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PackRevisionRow> {
    Ok(PackRevisionRow {
        id: r.get(0)?,
        pack_id: r.get(1)?,
        rev: r.get(2)?,
        data: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or(serde_json::Value::Null),
        digest: r.get(4)?,
        note: r.get(5)?,
        author: r.get(6)?,
        published_at: r.get(7)?,
    })
}
pub(crate) fn pack_draft_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<PackDraftRow> {
    Ok(PackDraftRow {
        pack_id: r.get(0)?,
        base_rev: r.get(1)?,
        rev: r.get(2)?,
        data: serde_json::from_str(&r.get::<_, String>(3)?).unwrap_or(serde_json::Value::Null),
        digest: r.get(4)?,
        changes: serde_json::from_str(&r.get::<_, String>(5)?).unwrap_or(serde_json::Value::Null),
        author: r.get(6)?,
        note: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}
/// 冲突时登记 FIFO 排队（同会话幂等），返回 (排队意图 id, 队内位置)。
pub(crate) fn enqueue_locked(
    conn: &Connection,
    session_id: &str,
    path: &str,
    baseline_hash: Option<&str>,
    now: i64,
) -> Result<(String, i64)> {
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM write_intents
             WHERE path = ?1 AND session_id = ?2 AND state = 'queued'
             ORDER BY rowid ASC LIMIT 1",
            params![path, session_id],
            |r| r.get(0),
        )
        .optional()?;
    let id = match existing {
        Some(id) => id,
        None => {
            let id = uuid::Uuid::new_v4().to_string();
            conn.execute(
                "INSERT INTO write_intents(id, session_id, path, state, baseline_hash, lease_until,
                    created_at, updated_at)
                 VALUES (?1, ?2, ?3, 'queued', ?4, NULL, ?5, ?5)",
                params![id, session_id, path, baseline_hash, now],
            )?;
            id
        }
    };
    // 用 rowid 保证同一毫秒内入队也有稳定 FIFO 顺序。
    let rowid: i64 = conn.query_row(
        "SELECT rowid FROM write_intents WHERE id = ?1",
        params![id],
        |r| r.get(0),
    )?;
    let position: i64 = conn.query_row(
        "SELECT COUNT(*) FROM write_intents WHERE path = ?1 AND state = 'queued' AND rowid <= ?2",
        params![path, rowid],
        |r| r.get(0),
    )?;
    Ok((id, position))
}
pub(crate) fn write_intent_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<WriteIntentRow> {
    Ok(WriteIntentRow {
        id: r.get(0)?,
        session_id: r.get(1)?,
        path: r.get(2)?,
        state: r.get(3)?,
        baseline_hash: r.get(4)?,
        lease_until: r.get(5)?,
        created_at: r.get(6)?,
        updated_at: r.get(7)?,
    })
}
pub(crate) fn inbox_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<InboxItemRow> {
    Ok(InboxItemRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        session_id: r.get(2)?,
        kind: r.get(3)?,
        title: r.get(4)?,
        reason: r.get(5)?,
        risk: r.get(6)?,
        state: r.get(7)?,
        payload: r
            .get::<_, Option<String>>(8)?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(serde_json::Value::Null),
        source: r.get(9)?,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
        decided_at: r.get(12)?,
        decided_by: r.get(13)?,
    })
}
