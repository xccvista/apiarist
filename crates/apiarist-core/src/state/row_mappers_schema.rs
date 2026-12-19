//! Store 内部辅助函数与行映射器。

use super::*;

pub(crate) fn purge_project_rows(tx: &rusqlite::Transaction<'_>, project_id: &str) -> Result<()> {
    // 会话派生
    tx.execute(
        "DELETE FROM messages WHERE session_id IN (SELECT id FROM sessions WHERE project_id = ?1)",
        params![project_id],
    )?;
    tx.execute("DELETE FROM permission_grants WHERE session_id IN (SELECT id FROM sessions WHERE project_id = ?1)", params![project_id])?;
    tx.execute("DELETE FROM write_intents WHERE session_id IN (SELECT id FROM sessions WHERE project_id = ?1)", params![project_id])?;
    tx.execute("DELETE FROM permission_requests WHERE session_id IN (SELECT id FROM sessions WHERE project_id = ?1)", params![project_id])?;
    tx.execute("DELETE FROM session_overrides WHERE session_id IN (SELECT id FROM sessions WHERE project_id = ?1)", params![project_id])?;
    tx.execute("DELETE FROM session_drafts WHERE session_id IN (SELECT id FROM sessions WHERE project_id = ?1)", params![project_id])?;
    tx.execute("DELETE FROM change_reviews WHERE session_id IN (SELECT id FROM sessions WHERE project_id = ?1)", params![project_id])?;
    tx.execute("DELETE FROM change_sets WHERE project_id = ?1 OR session_id IN (SELECT id FROM sessions WHERE project_id = ?1)", params![project_id])?;
    tx.execute("DELETE FROM client_events WHERE project_id = ?1 OR session_id IN (SELECT id FROM sessions WHERE project_id = ?1)", params![project_id])?;

    // 资产
    tx.execute(
        "DELETE FROM asset_refs WHERE asset_id IN (SELECT id FROM assets WHERE project_id = ?1)",
        params![project_id],
    )?;
    tx.execute(
        "DELETE FROM asset_events WHERE asset_id IN (SELECT id FROM assets WHERE project_id = ?1)",
        params![project_id],
    )?;
    tx.execute(
        "DELETE FROM trash_items WHERE project_id = ?1",
        params![project_id],
    )?;
    tx.execute(
        "DELETE FROM assets WHERE project_id = ?1",
        params![project_id],
    )?;

    // 知识
    tx.execute("DELETE FROM kn_snapshot_docs WHERE snapshot_id IN (SELECT id FROM kn_snapshots WHERE project_id = ?1)", params![project_id])?;
    tx.execute("DELETE FROM kn_verdicts WHERE card_id IN (SELECT id FROM kn_cards WHERE snapshot_id IN (SELECT id FROM kn_snapshots WHERE project_id = ?1))", params![project_id])?;
    tx.execute("DELETE FROM kn_origin_checks WHERE card_id IN (SELECT id FROM kn_cards WHERE snapshot_id IN (SELECT id FROM kn_snapshots WHERE project_id = ?1))", params![project_id])?;
    tx.execute("DELETE FROM kn_provenance WHERE card_id IN (SELECT id FROM kn_cards WHERE snapshot_id IN (SELECT id FROM kn_snapshots WHERE project_id = ?1))", params![project_id])?;
    tx.execute("DELETE FROM kn_cards WHERE snapshot_id IN (SELECT id FROM kn_snapshots WHERE project_id = ?1)", params![project_id])?;
    tx.execute(
        "DELETE FROM kn_snapshots WHERE project_id = ?1",
        params![project_id],
    )?;
    tx.execute(
        "DELETE FROM kn_sources WHERE project_id = ?1",
        params![project_id],
    )?;

    // 需求
    tx.execute("DELETE FROM spec_requirements WHERE spec_rev_id IN (SELECT id FROM spec_revisions WHERE spec_id IN (SELECT id FROM specs WHERE project_id = ?1))", params![project_id])?;
    tx.execute(
        "DELETE FROM spec_revisions WHERE spec_id IN (SELECT id FROM specs WHERE project_id = ?1)",
        params![project_id],
    )?;
    tx.execute("DELETE FROM requirement_links WHERE req_id IN (SELECT id FROM specs WHERE project_id = ?1)", params![project_id])?;
    tx.execute(
        "DELETE FROM specs WHERE project_id = ?1",
        params![project_id],
    )?;

    // 编排
    tx.execute(
        "DELETE FROM task_events WHERE project_id = ?1",
        params![project_id],
    )?;
    tx.execute(
        "DELETE FROM tasks WHERE project_id = ?1",
        params![project_id],
    )?;
    tx.execute(
        "DELETE FROM scopes WHERE project_id = ?1",
        params![project_id],
    )?;

    // 其它
    tx.execute(
        "DELETE FROM inbox_items WHERE project_id = ?1",
        params![project_id],
    )?;
    tx.execute(
        "DELETE FROM capabilities WHERE project_id = ?1",
        params![project_id],
    )?;
    tx.execute(
        "DELETE FROM schedules WHERE project_id = ?1",
        params![project_id],
    )?;
    tx.execute(
        "DELETE FROM outbox WHERE project_id = ?1",
        params![project_id],
    )?;
    tx.execute(
        "DELETE FROM sessions WHERE project_id = ?1",
        params![project_id],
    )?;

    Ok(())
}
pub(crate) fn audit_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<AuditRow> {
    Ok(AuditRow {
        id: r.get(0)?,
        at: r.get(1)?,
        session_id: r.get(2)?,
        action: r.get(3)?,
        path: r.get(4)?,
        approval: r.get(5)?,
        hash_before: r.get(6)?,
        hash_after: r.get(7)?,
        detail: r
            .get::<_, Option<String>>(8)?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or(serde_json::Value::Null),
    })
}
pub(crate) fn capability_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<CapabilityRow> {
    Ok(CapabilityRow {
        id: r.get(0)?,
        kind: r.get(1)?,
        name: r.get(2)?,
        version: r.get(3)?,
        description: r.get(4)?,
        scope: r.get(5)?,
        project_id: r.get(6)?,
        path: r.get(7)?,
        triggers: r
            .get::<_, Option<String>>(8)?
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default(),
        enabled: r.get::<_, i64>(9)? != 0,
        status: r.get(10)?,
        source: r.get(11)?,
        activation_count: r.get(12)?,
        last_activated_at: r.get(13)?,
        created_at: r.get(14)?,
        updated_at: r.get(15)?,
    })
}
pub(crate) fn is_slug(id: &str) -> bool {
    let mut chars = id.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}
pub(crate) fn schedule_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ScheduleRow> {
    Ok(ScheduleRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        pack_rev: r.get(2)?,
        flow: r.get(3)?,
        name: r.get(4)?,
        cron: r.get(5)?,
        output: r.get(6)?,
        enabled: r.get::<_, i64>(7)? != 0,
        next_run_at: r.get(8)?,
        created_at: r.get(9)?,
        updated_at: r.get(10)?,
        notify_session: r.get(11)?,
        pack_id: r.get(12)?,
    })
}
pub(crate) fn spec_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SpecRow> {
    Ok(SpecRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        name: r.get(2)?,
        status: r.get(3)?,
        created_at: r.get(4)?,
    })
}
pub(crate) fn spec_revision_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SpecRevisionRow> {
    Ok(SpecRevisionRow {
        id: r.get(0)?,
        spec_id: r.get(1)?,
        rev: r.get(2)?,
        source_path: r.get(3)?,
        content_hash: r.get(4)?,
        created_at: r.get(5)?,
    })
}
pub(crate) fn kn_source_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<KnSourceRow> {
    Ok(KnSourceRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        spec_id: r.get(2)?,
        name: r.get(3)?,
        path: r.get(4)?,
        body: r.get(5)?,
        content_hash: r.get(6)?,
        dirty: r.get::<_, i64>(7)? != 0,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}
pub(crate) fn kn_snapshot_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<KnSnapshotRow> {
    Ok(KnSnapshotRow {
        id: r.get(0)?,
        project_id: r.get(1)?,
        spec_id: r.get(2)?,
        seq: r.get(3)?,
        status: r.get(4)?,
        content_hash: r.get(5)?,
        doc_count: r.get(6)?,
        claims: r
            .get::<_, Option<String>>(7)?
            .and_then(|s| serde_json::from_str(&s).ok()),
        author: r.get(8)?,
        note: r.get(9)?,
        created_at: r.get(10)?,
        updated_at: r.get(11)?,
        card_count: r.get(12)?,
        confirmed_count: r.get(13)?,
    })
}
pub(crate) fn kn_card_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<KnCardRow> {
    let provenance: Option<String> = r.get(5)?;
    Ok(KnCardRow {
        id: r.get(0)?,
        snapshot_id: r.get(1)?,
        title: r.get(2)?,
        body: r.get(3)?,
        status: r.get(4)?,
        provenance: provenance.and_then(|s| serde_json::from_str(&s).ok()),
        created_at: r.get(6)?,
    })
}
pub(crate) fn kn_verdict_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<KnVerdictRow> {
    Ok(KnVerdictRow {
        card_id: r.get(0)?,
        status: r.get(1)?,
        superseded_by: r.get(2)?,
        evidence_asset: r.get(3)?,
        evidence_hash: r.get(4)?,
        decided_by: r.get(5)?,
        decided_at: r.get(6)?,
        note: r.get(7)?,
    })
}
pub(crate) fn kn_provenance_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<KnProvenanceRow> {
    Ok(KnProvenanceRow {
        id: r.get(0)?,
        card_id: r.get(1)?,
        kind: r.get(2)?,
        ref_id: r.get(3)?,
        doc_hash: r.get(4)?,
        quote_text: r.get(5)?,
        quote_offset: r.get(6)?,
        verified_at: r.get(7)?,
        verify_mode: r.get(8)?,
        created_at: r.get(9)?,
    })
}
/// 当前库版本；全新库（尚无 schema_version 表）返回 0。
pub(crate) fn read_version(conn: &Connection) -> Result<i64> {
    let has_table: bool = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_version'",
            [],
            |r| r.get::<_, i64>(0),
        )
        .map(|n| n > 0)?;
    if !has_table {
        return Ok(0);
    }
    let v: Option<i64> = conn
        .query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))
        .optional()?
        .flatten();
    Ok(v.unwrap_or(0))
}
pub(crate) fn has_column(conn: &Connection, table: &str, column: &str) -> Result<bool> {
    let n: i64 = conn.query_row(
        &format!("SELECT COUNT(*) FROM pragma_table_info('{table}') WHERE name = ?1"),
        params![column],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}
