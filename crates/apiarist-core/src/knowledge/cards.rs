//! 知识：卡片登记与裁定。

use crate::audit::{self, AuditEvent};

use crate::state::{KnCardRow, KnowledgeSummary, PendingKnCardRow, Store};

use anyhow::{anyhow, Result};

use serde_json::json;

use super::*;

pub fn add_card(
    store: &Store,
    snapshot_id: &str,
    title: &str,
    body: &str,
    status: &str,
    provenance: Option<&serde_json::Value>,
) -> Result<KnCardRow> {
    let card = store.add_kn_card(snapshot_id, title, body, status, provenance)?;
    let mut ev = AuditEvent::new(None, "knowledge.card.create");
    ev.detail = Some(json!({
        "snapshot_id": snapshot_id,
        "card_id": card.id,
        "status": card.status,
    }));
    audit::record(store, ev);
    Ok(card)
}

/// 裁定未决知识卡：定稿是吸收态；失败时不改状态。
pub fn decide_card(store: &Store, card_id: &str, status: &str) -> Result<KnCardRow> {
    let before = store
        .get_kn_card(card_id)?
        .ok_or_else(|| anyhow!("知识卡不存在: {card_id}"))?;
    let snapshot = store
        .get_kn_snapshot(&before.snapshot_id)?
        .ok_or_else(|| anyhow!("知识卡所属快照不存在: {}", before.snapshot_id))?;
    let card = store.decide_kn_card(card_id, status)?;
    let mut ev = AuditEvent::new(None, "knowledge.card.decide");
    ev.detail = Some(json!({
        "project_id": snapshot.project_id,
        "spec_id": snapshot.spec_id,
        "snapshot_id": snapshot.id,
        "seq": snapshot.seq,
        "card_id": card.id,
        "from_status": before.status,
        "to_status": card.status,
        "deep_link": card_link(&snapshot.project_id, &snapshot.spec_id, &snapshot.id, &card.id),
    }));
    audit::record(store, ev);
    Ok(card)
}

pub fn summary(store: &Store, project_id: &str) -> Result<KnowledgeSummary> {
    store.knowledge_summary(project_id)
}

/// 未决知识卡（项目 / 需求范围）；知识页与需求链路共用同一查询（FR-KN-15）。
pub fn pending(
    store: &Store,
    project_id: &str,
    spec_id: Option<&str>,
) -> Result<Vec<PendingKnCardRow>> {
    store.list_pending_kn_cards(project_id, spec_id)
}
