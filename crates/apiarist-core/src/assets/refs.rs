//! assets：引用、详情与统计。

use crate::state::{AssetRow, AssetStats, Store};

use anyhow::{bail, Result};

use serde_json::json;

use super::*;

/// 登记引用信号；重复引用不重复计数，scratch 自动升级 artifact。
pub fn add_ref(
    store: &Store,
    asset_id: &str,
    kind: &str,
    ref_id: &str,
    note: Option<&str>,
) -> Result<Option<AssetRow>> {
    let before = load(store, asset_id)?;
    if !matches!(before.state.as_str(), "scratch" | "artifact" | "archived") {
        bail!("只能引用活跃资产（当前 {}）", before.state);
    }
    let inserted = store.add_asset_ref(asset_id, kind, ref_id, note)?;
    if inserted {
        let after = load(store, asset_id)?;
        record(
            store,
            &after,
            "asset.reference",
            json!({
                "kind": kind,
                "ref_id": ref_id,
                "from": before.state,
                "to": after.state,
            }),
        );
        Ok(Some(after))
    } else {
        Ok(None)
    }
}

pub fn detail(store: &Store, id: &str) -> Result<AssetDetail> {
    let asset = load(store, id)?;
    let refs = store.list_asset_refs(id)?;
    let events = store.list_asset_events(id, 100)?;
    Ok(AssetDetail {
        delete_condition: delete_condition(&asset.state).to_string(),
        asset,
        refs,
        events,
    })
}

pub fn stats(store: &Store, project_id: &str) -> Result<AssetStats> {
    store.asset_stats(project_id)
}

/// 删除条件文案（FR-ASSET-08：状态与删除条件必须同时可见）。
pub fn delete_condition(state: &str) -> &'static str {
    match state {
        "artifact" => "仅手动删除；不参与自动淘汰",
        "scratch" => "会话结束转冷归档，不在结束那一刻判定删/留",
        "archived" => "超保留期 + 零引用 + 容量触顶，三重条件同时满足才逐级清除",
        "deleted" => "回收窗口内可回滚；超窗后进入墓碑流程",
        "tombstone" => "已进入墓碑；保留期后可物理清除（不可逆）",
        _ => "未知状态",
    }
}
