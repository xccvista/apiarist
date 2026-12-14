//! assets：清理与彻底删除。

use crate::state::{AssetRow, Store};

use anyhow::{anyhow, bail, Result};

use serde_json::json;

use std::path::Path;

use super::*;

/// deleted（超期 + 零引用）→ tombstone。返回下沉数量。
pub fn purge(store: &Store, project_id: &str) -> Result<usize> {
    let now = chrono::Utc::now().timestamp_millis();
    let candidates: Vec<AssetRow> = store
        .list_assets(project_id, Some("deleted"), None, None, None)?
        .into_iter()
        .filter(|a| a.ref_count == 0 && a.purge_at.map(|at| at <= now).unwrap_or(false))
        .collect();
    let mut moved = 0usize;
    for asset in candidates {
        if store.mark_asset_tombstone(&asset.id, now + TOMBSTONE_RETENTION_DAYS * DAY_MS)? {
            let after = load(store, &asset.id)?;
            record(
                store,
                &after,
                "asset.purge",
                json!({
                    "from": "deleted",
                    "to": "tombstone",
                    "restorable": after.restorable,
                    "retention_days": TOMBSTONE_RETENTION_DAYS,
                }),
            );
            moved += 1;
        }
    }
    Ok(moved)
}

/// L3 物理清除：仅 tombstone + 零引用 + 保留期已过。
///
/// # Errors
///
/// - 资产不满足清除前置：非 `tombstone` 状态、仍可恢复、或引用计数非零；
/// - 墓碑保留期未满；
/// - 物理删除文件失败，或清除后状态复核发现状态已变（并发）——返回错误而非谎报成功。
pub fn clear(store: &Store, id: &str) -> Result<AssetRow> {
    let before = load(store, id)?;
    if before.state != "tombstone" || !before.restorable || before.ref_count != 0 {
        bail!("只有可恢复、零引用且已进入墓碑的资产可以物理清除");
    }
    let now = chrono::Utc::now().timestamp_millis();
    if before.purge_at.map(|at| at > now).unwrap_or(false) {
        bail!("墓碑保留期未满，暂不物理清除");
    }
    if let Some((_, stored, _)) = store.latest_trash_for_asset(id)? {
        if !stored.is_empty() {
            let p = Path::new(&stored);
            if p.exists() {
                std::fs::remove_file(p)
                    .map_err(|e| anyhow!("物理清除 {} 失败：{e}", p.display()))?;
            }
        }
    }
    if !store.mark_asset_cleared(id)? {
        bail!("资产状态已变化，清除未生效");
    }
    let after = load(store, id)?;
    record(
        store,
        &after,
        "asset.clear",
        json!({ "level": "L3", "irreversible": true }),
    );
    Ok(after)
}
