//! 知识：来源登记与保存。

use crate::audit::{self, AuditEvent};

use crate::state::{KnSourceRow, Store, WriteIntentClaim};

use anyhow::{anyhow, Result};

use serde_json::json;

use super::*;

pub fn create_source(
    store: &Store,
    project_id: &str,
    spec_id: &str,
    name: &str,
    path: Option<&str>,
    body: &str,
) -> Result<KnSourceRow> {
    let source = store.create_kn_source(project_id, spec_id, name, path, body)?;
    let mut ev = AuditEvent::new(None, "knowledge.source.create");
    ev.path = path.map(str::to_string);
    ev.detail = Some(json!({
        "project_id": project_id,
        "spec_id": spec_id,
        "source_id": source.id,
        "content_hash": source.content_hash,
    }));
    audit::record(store, ev);
    Ok(source)
}

/// 保存源文档工作副本：只标 dirty，不改快照（FR-KN-12/13）。
///
/// 生产入口用 [`save_source`]：先申请写意图，再更新工作副本并写审计。
pub(crate) fn update_source(store: &Store, source_id: &str, body: &str) -> Result<KnSourceRow> {
    let before = store
        .get_kn_source(source_id)?
        .ok_or_else(|| anyhow!("源文档不存在: {source_id}"))?;
    let source = store.update_kn_source(source_id, body)?;
    let mut ev = AuditEvent::new(None, "knowledge.source.save");
    ev.path = before.path.clone();
    ev.hash_before = Some(before.content_hash);
    ev.hash_after = Some(source.content_hash.clone());
    ev.detail = Some(json!({
        "project_id": source.project_id,
        "spec_id": source.spec_id,
        "source_id": source.id,
        "dirty": true,
        "snapshot_touched": false,
    }));
    audit::record(store, ev);
    Ok(source)
}

/// 保存源文档：先按文档路径申请写意图，获准后才更新工作副本；失败不留半成品。
///
/// - 写意图冲突（其他会话持有）→ 直接报错，工作副本不变；
/// - 成功后提交意图，并写审计（含意图 id、操作者）；
/// - 不触发派生、不改快照（FR-KN-13）。
pub fn save_source(
    store: &Store,
    source_id: &str,
    body: &str,
    editor: &str,
) -> Result<KnSourceRow> {
    let before = store
        .get_kn_source(source_id)?
        .ok_or_else(|| anyhow!("源文档不存在: {source_id}"))?;
    let path = source_intent_path(&before);
    let intent_id = match store.claim_write_intent(
        editor,
        &path,
        Some(&before.content_hash),
        None,
    )? {
        WriteIntentClaim::Granted(row) => row.id,
        WriteIntentClaim::Conflict {
            holder_session,
            queue_position,
            ..
        } => {
            anyhow::bail!(
                "源文档正被 {holder_session} 编辑（写意图冲突，队列位置 {queue_position}）；请稍后重试"
            );
        }
    };

    let saved = match update_source(store, source_id, body) {
        Ok(row) => row,
        Err(e) => {
            store.abort_write_intent(&intent_id).ok();
            return Err(e);
        }
    };
    store.commit_write_intent(&intent_id)?;

    let mut ev = AuditEvent::new(None, "knowledge.source.write_intent");
    ev.path = Some(path);
    ev.detail = Some(json!({
        "project_id": saved.project_id,
        "spec_id": saved.spec_id,
        "source_id": saved.id,
        "editor": editor,
        "write_intent_id": intent_id,
        "dirty": true,
        "snapshot_touched": false,
    }));
    audit::record(store, ev);
    Ok(saved)
}
