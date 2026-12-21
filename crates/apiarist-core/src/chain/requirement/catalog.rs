//! 需求创建、列表与详情查询。

use anyhow::{bail, Result};
use rusqlite::{params, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use serde_json::json;

use crate::state::Store;

use super::rows::{
    allocate_code, audit_requirement, base_audit_detail, ensure_project, fetch_requirement,
};
use super::{Requirement, RequirementDecision, RequirementRevision, RequirementRound, STATUSES};

/// `chain/requirement/get` 的返回：需求、修订、轮次、决定与关联的 Spec 条目。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequirementDetail {
    pub requirement: Requirement,
    pub revisions: Vec<RequirementRevision>,
    pub rounds: Vec<RequirementRound>,
    pub decisions: Vec<RequirementDecision>,
    pub spec_links: Vec<String>,
}

pub fn create(
    store: &Store,
    project_id: &str,
    title: &str,
    goal: Option<&str>,
    acceptance: Option<&str>,
    upstream_id: Option<&str>,
) -> Result<Requirement> {
    let title = title.trim();
    if title.is_empty() {
        bail!("需求标题不能为空");
    }
    if title.chars().count() > 200 {
        bail!("需求标题不能超过 200 个字符");
    }
    let goal = goal.unwrap_or("").trim().to_string();
    let acceptance = acceptance.unwrap_or("").trim().to_string();
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    ensure_project(&tx, project_id)?;
    if let Some(up) = upstream_id {
        let exists: Option<i64> = tx
            .query_row(
                "SELECT 1 FROM requirements WHERE id = ?1 AND project_id = ?2",
                params![up, project_id],
                |r| r.get(0),
            )
            .optional()?;
        if exists.is_none() {
            bail!("上游需求不存在: {up}");
        }
    }
    let code = allocate_code(&tx, project_id)?;
    let id = uuid::Uuid::new_v4().to_string();
    let now = crate::state::now_ms();
    tx.execute(
        "INSERT INTO requirements
         (id, project_id, code, title, status, current_revision, current_round, upstream_id,
          created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, 'initiated', 1, 1, ?5, ?6, ?6)",
        params![id, project_id, code, title, upstream_id, now],
    )?;
    tx.execute(
        "INSERT INTO requirement_revisions (requirement_id, revision, goal, acceptance, created_at)
         VALUES (?1, 1, ?2, ?3, ?4)",
        params![id, goal, acceptance, now],
    )?;
    tx.execute(
        "INSERT INTO requirement_rounds (requirement_id, round, revision, status)
         VALUES (?1, 1, 1, 'open')",
        params![id],
    )?;
    let req = fetch_requirement(&tx, &id)?;
    tx.commit()?;
    drop(guard);
    let mut detail = base_audit_detail(&req);
    if let Some(obj) = detail.as_object_mut() {
        obj.insert("title".into(), json!(req.title));
        obj.insert("status".into(), json!(req.status));
    }
    audit_requirement(store, "chain.requirement.create", detail);
    Ok(req)
}

pub fn list(store: &Store, project_id: &str, status: Option<&str>) -> Result<Vec<Requirement>> {
    if let Some(s) = status {
        if !STATUSES.contains(&s) {
            bail!("未知需求状态: {s}");
        }
    }
    let conn = store.conn();
    ensure_project(&conn, project_id)?;
    let mut stmt = conn.prepare(
        "SELECT id, project_id, code, title, status, current_revision, current_round,
                upstream_id, created_at, updated_at
         FROM requirements
         WHERE project_id = ?1 AND (?2 IS NULL OR status = ?2)
         ORDER BY updated_at DESC, created_at DESC, code ASC",
    )?;
    let rows = stmt
        .query_map(params![project_id, status], |r| {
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
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

pub fn get(store: &Store, requirement_id: &str) -> Result<RequirementDetail> {
    let conn = store.conn();
    let requirement = fetch_requirement(&conn, requirement_id)?;
    let revisions = {
        let mut stmt = conn.prepare(
            "SELECT requirement_id, revision, goal, acceptance, created_at
             FROM requirement_revisions WHERE requirement_id = ?1 ORDER BY revision ASC",
        )?;
        let rows = stmt
            .query_map(params![requirement_id], |r| {
                Ok(RequirementRevision {
                    requirement_id: r.get(0)?,
                    revision: r.get(1)?,
                    goal: r.get(2)?,
                    acceptance: r.get(3)?,
                    created_at: r.get(4)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    let rounds = {
        let mut stmt = conn.prepare(
            "SELECT requirement_id, round, revision, status, submitted_at, decided_at
             FROM requirement_rounds WHERE requirement_id = ?1 ORDER BY round ASC",
        )?;
        let rows = stmt
            .query_map(params![requirement_id], |r| {
                Ok(RequirementRound {
                    requirement_id: r.get(0)?,
                    round: r.get(1)?,
                    revision: r.get(2)?,
                    status: r.get(3)?,
                    submitted_at: r.get(4)?,
                    decided_at: r.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    let decisions = {
        let mut stmt = conn.prepare(
            "SELECT id, requirement_id, revision, round, decision, actor, actor_source, channel,
                    expected_revision, expected_round, payload, created_at
             FROM requirement_decisions WHERE requirement_id = ?1
             ORDER BY created_at ASC, rowid ASC",
        )?;
        let rows = stmt
            .query_map(params![requirement_id], |r| {
                let payload: Option<String> = r.get(10)?;
                Ok(RequirementDecision {
                    id: r.get(0)?,
                    requirement_id: r.get(1)?,
                    revision: r.get(2)?,
                    round: r.get(3)?,
                    decision: r.get(4)?,
                    actor: r.get(5)?,
                    actor_source: r.get(6)?,
                    channel: r.get(7)?,
                    expected_revision: r.get(8)?,
                    expected_round: r.get(9)?,
                    payload: payload.and_then(|p| serde_json::from_str(&p).ok()),
                    created_at: r.get(11)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    let spec_links = {
        let mut stmt = conn.prepare(
            "SELECT spec_requirement_id FROM requirement_spec_links
             WHERE requirement_id = ?1 ORDER BY created_at ASC",
        )?;
        let rows = stmt
            .query_map(params![requirement_id], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        rows
    };
    Ok(RequirementDetail {
        requirement,
        revisions,
        rounds,
        decisions,
        spec_links,
    })
}
