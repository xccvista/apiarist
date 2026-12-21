//! 需求聚合的共享查询与写入辅助（全部在调用方事务内执行）。

use anyhow::{bail, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::audit::{self, AuditEvent};
use crate::state::Store;

use super::{status_zh, Requirement, RequirementDecision, RequirementRevision, RequirementRound};

const REQ_COLUMNS: &str = "id, project_id, code, title, status, current_revision, current_round, \
                           upstream_id, created_at, updated_at";

fn map_requirement(r: &rusqlite::Row<'_>) -> rusqlite::Result<Requirement> {
    Ok(Requirement {
        id: r.get(0)?,
        project_id: r.get(1)?,
        code: r.get(2)?,
        title: r.get(3)?,
        status: r.get(4)?,
        current_revision: r.get(5)?,
        current_round: r.get(6)?,
        upstream_id: r.get(7)?,
        created_at: r.get(8)?,
        updated_at: r.get(9)?,
    })
}

fn map_revision(r: &rusqlite::Row<'_>) -> rusqlite::Result<RequirementRevision> {
    Ok(RequirementRevision {
        requirement_id: r.get(0)?,
        revision: r.get(1)?,
        goal: r.get(2)?,
        acceptance: r.get(3)?,
        created_at: r.get(4)?,
    })
}

fn map_round(r: &rusqlite::Row<'_>) -> rusqlite::Result<RequirementRound> {
    Ok(RequirementRound {
        requirement_id: r.get(0)?,
        round: r.get(1)?,
        revision: r.get(2)?,
        status: r.get(3)?,
        submitted_at: r.get(4)?,
        decided_at: r.get(5)?,
    })
}

pub(super) fn ensure_project(conn: &Connection, project_id: &str) -> Result<()> {
    let exists: Option<i64> = conn
        .query_row(
            "SELECT 1 FROM projects WHERE id = ?1",
            params![project_id],
            |r| r.get(0),
        )
        .optional()?;
    if exists.is_none() {
        bail!("项目不存在: {project_id}");
    }
    Ok(())
}

pub(super) fn fetch_requirement(conn: &Connection, id: &str) -> Result<Requirement> {
    let row = conn
        .query_row(
            &format!("SELECT {REQ_COLUMNS} FROM requirements WHERE id = ?1"),
            params![id],
            map_requirement,
        )
        .optional()?;
    row.ok_or_else(|| anyhow::anyhow!("需求不存在: {id}"))
}

pub(super) fn allocate_code(conn: &Connection, project_id: &str) -> Result<String> {
    let mut stmt = conn.prepare("SELECT code FROM requirements WHERE project_id = ?1")?;
    let codes = stmt
        .query_map(params![project_id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let max = codes
        .iter()
        .filter_map(|c| c.strip_prefix("REQ-"))
        .filter_map(|n| n.parse::<i64>().ok())
        .max()
        .unwrap_or(0);
    Ok(format!("REQ-{:03}", max + 1))
}

pub(super) fn latest_round(conn: &Connection, requirement_id: &str) -> Result<RequirementRound> {
    let row = conn
        .query_row(
            "SELECT requirement_id, round, revision, status, submitted_at, decided_at
             FROM requirement_rounds WHERE requirement_id = ?1
             ORDER BY round DESC LIMIT 1",
            params![requirement_id],
            map_round,
        )
        .optional()?;
    row.ok_or_else(|| anyhow::anyhow!("需求缺少轮次记录: {requirement_id}"))
}

pub(super) fn fetch_revision(
    conn: &Connection,
    requirement_id: &str,
    revision: i64,
) -> Result<RequirementRevision> {
    let row = conn
        .query_row(
            "SELECT requirement_id, revision, goal, acceptance, created_at
             FROM requirement_revisions WHERE requirement_id = ?1 AND revision = ?2",
            params![requirement_id, revision],
            map_revision,
        )
        .optional()?;
    row.ok_or_else(|| anyhow::anyhow!("需求缺少修订记录: {requirement_id}@{revision}"))
}

pub(super) fn check_expected(
    req: &Requirement,
    expected_revision: i64,
    expected_round: i64,
) -> Result<()> {
    if req.current_revision != expected_revision || req.current_round != expected_round {
        bail!(
            "需求已变化：当前修订 {}、轮次 {}、状态 {}，请回读后重试",
            req.current_revision,
            req.current_round,
            status_zh(&req.status)
        );
    }
    Ok(())
}

pub(super) fn insert_decision(
    conn: &Connection,
    req: &Requirement,
    decision: &str,
    channel: &str,
    expected_revision: i64,
    expected_round: i64,
    payload: Option<Value>,
) -> Result<RequirementDecision> {
    let id = uuid::Uuid::new_v4().to_string();
    let now = crate::state::now_ms();
    let payload_text = match &payload {
        Some(v) => Some(serde_json::to_string(v)?),
        None => None,
    };
    conn.execute(
        "INSERT INTO requirement_decisions
         (id, requirement_id, revision, round, decision, actor, actor_source, channel,
          expected_revision, expected_round, payload, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, 'user', 'default', ?6, ?7, ?8, ?9, ?10)",
        params![
            id,
            req.id,
            req.current_revision,
            req.current_round,
            decision,
            channel,
            expected_revision,
            expected_round,
            payload_text,
            now
        ],
    )?;
    Ok(RequirementDecision {
        id,
        requirement_id: req.id.clone(),
        revision: req.current_revision,
        round: req.current_round,
        decision: decision.to_string(),
        actor: "user".to_string(),
        actor_source: "default".to_string(),
        channel: channel.to_string(),
        expected_revision,
        expected_round,
        payload,
        created_at: now,
    })
}

pub(super) fn audit_requirement(store: &Store, action: &str, detail: Value) {
    let mut ev = AuditEvent::new(None, action);
    ev.detail = Some(detail);
    audit::record(store, ev);
}

pub(super) fn base_audit_detail(req: &Requirement) -> Value {
    json!({
        "projectId": req.project_id,
        "requirementId": req.id,
        "code": req.code,
        "actor": "user",
        "actor_source": "default",
    })
}
