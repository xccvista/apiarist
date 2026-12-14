//! 知识：锁定与吊销。

use crate::audit::{self, AuditEvent};

use crate::state::{KnSnapshotRow, Store};

use anyhow::{anyhow, Result};

use serde_json::json;

use super::*;

/// 锁定派生 / 重新派生（`regenerate = true` 先把旧 locked 标 superseded）。
pub fn lock(
    store: &Store,
    project_id: &str,
    spec_id: &str,
    author: &str,
    note: Option<&str>,
    regenerate: bool,
) -> Result<KnSnapshotRow> {
    let snapshot = store.lock_knowledge_snapshot(project_id, spec_id, author, note, regenerate)?;
    let mut ev = AuditEvent::new(
        None,
        if regenerate {
            "knowledge.snapshot.regenerate"
        } else {
            "knowledge.snapshot.lock"
        },
    );
    ev.detail = Some(json!({
        "project_id": project_id,
        "spec_id": spec_id,
        "snapshot_id": snapshot.id,
        "seq": snapshot.seq,
        "content_hash": snapshot.content_hash,
        "doc_count": snapshot.doc_count,
        "author": author,
        "regenerate": regenerate,
        "deep_link": snapshot_link(project_id, spec_id, &snapshot.id),
    }));
    audit::record(store, ev);
    Ok(snapshot)
}

/// 撤销锁定：只解除当前定稿，不删快照、不删源文档、不撤审计。
pub fn revoke(store: &Store, snapshot_id: &str, note: Option<&str>) -> Result<KnSnapshotRow> {
    let before = store
        .get_kn_snapshot(snapshot_id)?
        .ok_or_else(|| anyhow!("快照不存在: {snapshot_id}"))?;
    if !store.revoke_kn_snapshot(snapshot_id, note)? {
        anyhow::bail!("只有生效中的快照可以撤销（当前 {}）", before.status);
    }
    let after = store
        .get_kn_snapshot(snapshot_id)?
        .ok_or_else(|| anyhow!("快照撤销后读不回"))?;
    let mut ev = AuditEvent::new(None, "knowledge.snapshot.revoke");
    ev.detail = Some(json!({
        "project_id": after.project_id,
        "spec_id": after.spec_id,
        "snapshot_id": after.id,
        "seq": after.seq,
        "note": note,
    }));
    audit::record(store, ev);
    Ok(after)
}
