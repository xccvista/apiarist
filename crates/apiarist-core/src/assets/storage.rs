//! assets：保留、归档与回收站。

use crate::state::{AssetRow, Store};

use anyhow::{bail, Result};

use serde_json::json;

use super::*;

/// scratch → artifact（显式「保留为成果」）。
pub fn preserve(store: &Store, id: &str) -> Result<AssetRow> {
    let before = load(store, id)?;
    if !store.preserve_asset(id)? {
        bail!("只有 scratch 可以保留为成果（当前 {}）", before.state);
    }
    let after = load(store, id)?;
    record(
        store,
        &after,
        "asset.preserve",
        json!({ "from": before.state, "to": "artifact" }),
    );
    Ok(after)
}

/// scratch / artifact → archived（手动冷归档，之后仍可恢复）。
pub fn archive(store: &Store, id: &str) -> Result<AssetRow> {
    let before = load(store, id)?;
    if !store.archive_asset(id)? {
        bail!(
            "只有 scratch / artifact 可以冷归档（当前 {}）",
            before.state
        );
    }
    let after = load(store, id)?;
    record(
        store,
        &after,
        "asset.archive",
        json!({ "from": before.state, "to": "archived" }),
    );
    Ok(after)
}

/// 会话结束：把该会话的全部 `scratch` 迁入冷归档。
///
/// 规则（需求 §7.5）：**不做删留判断、不弹窗**；`artifact` 不随之移动。
pub fn archive_session_scratch(store: &Store, session_id: &str) -> Result<usize> {
    let scratch: Vec<AssetRow> = store
        .list_assets_by_session(session_id)?
        .into_iter()
        .filter(|a| a.state == "scratch")
        .collect();
    let mut archived = 0usize;
    for asset in scratch {
        if store.archive_asset(&asset.id)? {
            let after = load(store, &asset.id)?;
            record(
                store,
                &after,
                "asset.archive",
                json!({
                    "from": "scratch",
                    "to": "archived",
                    "reason": "session_ended",
                    "session_id": session_id,
                }),
            );
            archived += 1;
        }
    }
    Ok(archived)
}
