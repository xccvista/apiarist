//! industry：stage。

use anyhow::{anyhow, Result};
use serde_json::{json, Value};

use crate::audit::{self, AuditEvent};
use crate::state::Store;

use super::*;

/// 阶段推进：只在内核写裁决之后调用。阶段不落库，按 verified 裁决数逐阶推进，
/// 因此读路径永远不加写锁——满足「阶段推进不得阻断只读视图」（FR-IND-38）。
pub fn stage_advance(store: &Store, project_id: &str, actor: &str) -> Result<Value> {
    let project = store
        .get_project(project_id)?
        .ok_or_else(|| anyhow!("项目不存在: {project_id}"))?;
    let Some(pack_id) = project.industry.clone() else {
        return Ok(json!({
            "current": Value::Null,
            "stages": [],
            "reason": "项目未绑定行业包",
        }));
    };
    let detail_json = detail(store, &pack_id).unwrap_or(Value::Null);
    let data = detail_json
        .get("draft")
        .and_then(|d| d.get("data"))
        .or_else(|| detail_json.get("revision").and_then(|d| d.get("data")))
        .cloned()
        .unwrap_or(Value::Null);
    let stages = lifecycle_stages(&data);
    if stages.is_empty() {
        return Ok(json!({
            "current": Value::Null,
            "stages": stages,
            "reason": "行业包未声明生命周期",
        }));
    }
    let (verified, failed) = store.count_task_verdicts(project_id)?;
    let last = stages.len() as i64 - 1;
    let index = verified.min(last).max(0);
    let current = stages.get(index as usize).cloned().unwrap_or(Value::Null);
    let mut ev = AuditEvent::new(None, "industry.stage.advance");
    ev.detail = Some(json!({
        "project_id": project_id,
        "pack_id": pack_id,
        "stage_index": index,
        "stage_name": current.get("name").cloned().unwrap_or(Value::Null),
        "verified_tasks": verified,
        "failed_tasks": failed,
        "actor": actor,
    }));
    audit::record(store, ev);
    Ok(json!({
        "current": current,
        "index": index,
        "stages": stages,
        "verifiedTasks": verified,
        "failedTasks": failed,
    }))
}

/// 包详情：注册表条目 + 当前正式修订 + 草稿 + 最近 4 条修订。
pub fn detail(store: &Store, pack_id: &str) -> Result<Value> {
    let pack = store
        .get_industry_pack(pack_id)?
        .ok_or_else(|| anyhow!("行业包不存在: {pack_id}"))?;
    let revision = store.get_pack_revision(pack_id, pack.rev)?;
    let draft = store.get_pack_draft(pack_id)?;
    let history = store.list_pack_revisions(pack_id, 4)?;
    Ok(json!({
        "pack": pack,
        "revision": revision,
        "draft": draft,
        "history": history,
    }))
}
