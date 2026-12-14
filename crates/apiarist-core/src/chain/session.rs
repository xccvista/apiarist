//! 交付链：会话级链路投影。

use crate::state::Store;

use anyhow::Result;

use super::*;

/// 会话收据关联：查 `requirement_links` 中 kind='session' 且 ref_id=session_id 的链接，
/// 找到 req_id 对应 spec，返回 `{specId, done, total, segments}`。
/// 无关联时 specId=null。
pub fn session_progress(
    store: &Store,
    project_id: &str,
    session_id: &str,
) -> Result<serde_json::Value> {
    let empty = || {
        Ok(serde_json::json!({
            "specId": null,
            "done": 0,
            "total": 0,
            "segments": [],
        }))
    };
    let links = store.list_requirement_links_for_ref("session", session_id)?;
    let Some(first) = links.first() else {
        return empty();
    };
    let Some((spec_id, _rev)) = store.spec_for_requirement(&first.req_id)? else {
        return empty();
    };
    let projection = project(store, &spec_id)?;
    if !project_id.is_empty() && projection.spec.project_id != project_id {
        return empty();
    }
    let total = projection.segments.len();
    let done = projection
        .segments
        .iter()
        .filter(|s| s.status == "done")
        .count();
    let segments: Vec<serde_json::Value> = projection
        .segments
        .iter()
        .map(|s| {
            serde_json::json!({
                "id": s.id,
                "name": s.name,
                "status": s.status,
                "summary": s.summary,
            })
        })
        .collect();
    Ok(serde_json::json!({
        "specId": spec_id,
        "done": done,
        "total": total,
        "segments": segments,
    }))
}
