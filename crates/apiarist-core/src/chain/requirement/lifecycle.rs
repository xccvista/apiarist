//! 生命周期决定与修订（补证 / 改范围）。

use anyhow::{bail, Result};
use rusqlite::{params, TransactionBehavior};
use serde_json::json;

use crate::state::Store;

use super::rows::{
    audit_requirement, base_audit_detail, check_expected, fetch_requirement, fetch_revision,
    insert_decision, latest_round,
};
use super::{status_zh, validate_channel, validate_decision, Requirement};

/// `chain/requirement/decide` 入参（创建/落库类具名结构体，避免长位置参数）。
pub struct DecideInput<'a> {
    pub requirement_id: &'a str,
    pub decision: &'a str,
    pub expected_revision: i64,
    pub expected_round: i64,
    pub channel: &'a str,
    pub note: Option<&'a str>,
}

/// `chain/requirement/revise` 入参。
pub struct ReviseInput<'a> {
    pub requirement_id: &'a str,
    pub mode: &'a str,
    pub expected_revision: i64,
    pub expected_round: i64,
    pub channel: &'a str,
    pub goal: Option<&'a str>,
    pub acceptance: Option<&'a str>,
    pub note: Option<&'a str>,
}

fn trimmed_note(note: Option<&str>) -> Option<String> {
    note.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

pub fn decide(
    store: &Store,
    input: &DecideInput<'_>,
) -> Result<(Requirement, super::RequirementDecision)> {
    validate_channel(input.channel)?;
    validate_decision(input.decision)?;
    let note = trimmed_note(input.note);
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let req = fetch_requirement(&tx, input.requirement_id)?;
    check_expected(&req, input.expected_revision, input.expected_round)?;
    let round = latest_round(&tx, &req.id)?;
    let now = crate::state::now_ms();
    let new_status = match input.decision {
        "confirm" => {
            if req.status != "initiated" {
                bail!(
                    "当前状态「{}」不能执行决定「confirm」",
                    status_zh(&req.status)
                );
            }
            "in_progress"
        }
        "submit" => {
            if req.status != "in_progress" {
                bail!(
                    "当前状态「{}」不能执行决定「submit」",
                    status_zh(&req.status)
                );
            }
            if round.status != "open" {
                bail!(
                    "当前轮次状态为「{}」，不能提交验收（退回后须先修订开启新一轮）",
                    round.status
                );
            }
            tx.execute(
                "UPDATE requirement_rounds SET status = 'pending_acceptance', submitted_at = ?3
                 WHERE requirement_id = ?1 AND round = ?2",
                params![req.id, round.round, now],
            )?;
            "pending_acceptance"
        }
        "accept" => {
            if req.status != "pending_acceptance" || round.status != "pending_acceptance" {
                bail!(
                    "当前状态「{}」或轮次「{}」不能执行决定「accept」",
                    status_zh(&req.status),
                    round.status
                );
            }
            tx.execute(
                "UPDATE requirement_rounds SET status = 'accepted', decided_at = ?3
                 WHERE requirement_id = ?1 AND round = ?2",
                params![req.id, round.round, now],
            )?;
            "closed"
        }
        "return" => {
            if req.status != "pending_acceptance" || round.status != "pending_acceptance" {
                bail!(
                    "当前状态「{}」或轮次「{}」不能执行决定「return」",
                    status_zh(&req.status),
                    round.status
                );
            }
            if note.is_none() {
                bail!("退回必须填写理由");
            }
            tx.execute(
                "UPDATE requirement_rounds SET status = 'returned', decided_at = ?3
                 WHERE requirement_id = ?1 AND round = ?2",
                params![req.id, round.round, now],
            )?;
            "in_progress"
        }
        "terminate" => {
            if !matches!(
                req.status.as_str(),
                "initiated" | "in_progress" | "pending_acceptance"
            ) {
                bail!(
                    "当前状态「{}」不能执行决定「terminate」",
                    status_zh(&req.status)
                );
            }
            if note.is_none() {
                bail!("提前终止必须填写原因");
            }
            if matches!(round.status.as_str(), "open" | "pending_acceptance") {
                tx.execute(
                    "UPDATE requirement_rounds SET status = 'aborted', decided_at = ?3
                     WHERE requirement_id = ?1 AND round = ?2",
                    params![req.id, round.round, now],
                )?;
            }
            "closed"
        }
        "archive" => {
            if req.status != "closed" {
                bail!(
                    "当前状态「{}」不能执行决定「archive」",
                    status_zh(&req.status)
                );
            }
            let active: i64 = tx.query_row(
                "SELECT COUNT(*) FROM requirement_rounds
                 WHERE requirement_id = ?1 AND status IN ('open','pending_acceptance')",
                params![req.id],
                |r| r.get(0),
            )?;
            if active > 0 {
                bail!("仍有未结束的轮次，不能归档");
            }
            "archived"
        }
        _ => bail!("未知决定: {}", input.decision),
    };
    let payload = note.as_ref().map(|n| json!({ "note": n }));
    let decision = insert_decision(
        &tx,
        &req,
        input.decision,
        input.channel,
        input.expected_revision,
        input.expected_round,
        payload,
    )?;
    tx.execute(
        "UPDATE requirements SET status = ?2, updated_at = ?3 WHERE id = ?1",
        params![req.id, new_status, now],
    )?;
    let updated = fetch_requirement(&tx, &req.id)?;
    tx.commit()?;
    drop(guard);
    let mut detail = base_audit_detail(&updated);
    if let Some(obj) = detail.as_object_mut() {
        obj.insert("decision".into(), json!(input.decision));
        obj.insert("revision".into(), json!(decision.revision));
        obj.insert("round".into(), json!(decision.round));
        obj.insert("status".into(), json!(updated.status));
    }
    audit_requirement(store, "chain.requirement.decide", detail);
    Ok((updated, decision))
}

pub fn revise(store: &Store, input: &ReviseInput<'_>) -> Result<(Requirement, i64, i64)> {
    validate_channel(input.channel)?;
    if !matches!(input.mode, "supplement" | "scope_change") {
        bail!(
            "未知修订模式: {}（仅支持 supplement / scope_change）",
            input.mode
        );
    }
    let note = trimmed_note(input.note);
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let req = fetch_requirement(&tx, input.requirement_id)?;
    check_expected(&req, input.expected_revision, input.expected_round)?;
    let round = latest_round(&tx, &req.id)?;
    let now = crate::state::now_ms();
    let (new_revision, new_round) = match input.mode {
        "supplement" => {
            if req.status != "in_progress" {
                bail!(
                    "当前状态「{}」不能补证修订（仅进行中可补证）",
                    status_zh(&req.status)
                );
            }
            if round.status != "returned" {
                bail!("当前轮次尚未退回，无需补证");
            }
            let new_round = req.current_round + 1;
            tx.execute(
                "INSERT INTO requirement_rounds (requirement_id, round, revision, status)
                 VALUES (?1, ?2, ?3, 'open')",
                params![req.id, new_round, req.current_revision],
            )?;
            tx.execute(
                "UPDATE requirements SET current_round = ?2, updated_at = ?3 WHERE id = ?1",
                params![req.id, new_round, now],
            )?;
            (req.current_revision, new_round)
        }
        _ => {
            if !matches!(req.status.as_str(), "initiated" | "in_progress") {
                bail!(
                    "当前状态「{}」不能改范围修订（待验收中请先退回或通过）",
                    status_zh(&req.status)
                );
            }
            let current = fetch_revision(&tx, &req.id, req.current_revision)?;
            let goal = match input.goal {
                Some(g) => g.trim().to_string(),
                None => current.goal.clone(),
            };
            let acceptance = match input.acceptance {
                Some(a) => a.trim().to_string(),
                None => current.acceptance.clone(),
            };
            if goal == current.goal && acceptance == current.acceptance {
                bail!("修订内容未变化");
            }
            let new_revision = req.current_revision + 1;
            let new_round = req.current_round + 1;
            tx.execute(
                "INSERT INTO requirement_revisions
                 (requirement_id, revision, goal, acceptance, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![req.id, new_revision, goal, acceptance, now],
            )?;
            tx.execute(
                "INSERT INTO requirement_rounds (requirement_id, round, revision, status)
                 VALUES (?1, ?2, ?3, 'open')",
                params![req.id, new_round, new_revision],
            )?;
            tx.execute(
                "UPDATE requirements SET current_revision = ?2, current_round = ?3, updated_at = ?4
                 WHERE id = ?1",
                params![req.id, new_revision, new_round, now],
            )?;
            (new_revision, new_round)
        }
    };
    let mut payload = json!({
        "mode": input.mode,
        "toRevision": new_revision,
        "toRound": new_round,
    });
    if let (Some(n), Some(obj)) = (note.as_ref(), payload.as_object_mut()) {
        obj.insert("note".into(), json!(n));
    }
    let decision = insert_decision(
        &tx,
        &req,
        "revise",
        input.channel,
        input.expected_revision,
        input.expected_round,
        Some(payload),
    )?;
    let updated = fetch_requirement(&tx, &req.id)?;
    tx.commit()?;
    drop(guard);
    let mut detail = base_audit_detail(&updated);
    if let Some(obj) = detail.as_object_mut() {
        obj.insert("mode".into(), json!(input.mode));
        obj.insert("fromRevision".into(), json!(decision.revision));
        obj.insert("fromRound".into(), json!(decision.round));
        obj.insert("revision".into(), json!(new_revision));
        obj.insert("round".into(), json!(new_round));
    }
    audit_requirement(store, "chain.requirement.revise", detail);
    Ok((updated, new_revision, new_round))
}
