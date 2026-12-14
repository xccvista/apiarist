//! assets：删除、审批与恢复。

use crate::logging::LogErr;

use crate::audit::{self, AuditEvent};

use crate::state::{AssetRow, InboxItemInput, InboxItemRow, Store, TrashItemInput};

use anyhow::{anyhow, bail, Result};

use serde_json::{json, Value};

use std::path::{Path, PathBuf};

use super::*;

/// 软删除：文件移入回收区，账本标 `deleted`，窗口内可回滚。
pub fn delete(store: &Store, id: &str) -> Result<AssetRow> {
    let before = load(store, id)?;
    if !matches!(before.state.as_str(), "scratch" | "artifact" | "archived") {
        bail!("资产当前状态不可删除：{}", before.state);
    }
    let window = window_days(store);
    let now = chrono::Utc::now().timestamp_millis();
    let expires_at = now + window * DAY_MS;

    let source = Path::new(&before.path).to_path_buf();
    let mut stored_path = String::new();
    if source.exists() {
        let dir = trash_root(store).join("assets").join(&before.project_id);
        std::fs::create_dir_all(&dir)
            .map_err(|e| anyhow!("创建回收区 {} 失败：{e}", dir.display()))?;
        let mut dest = dir.join(format!("{}-{}", before.id, before.name));
        let mut seq = 1;
        while dest.exists() {
            dest = dir.join(format!("{}-{}-{}", before.id, seq, before.name));
            seq += 1;
        }
        move_file(&source, &dest)?;
        stored_path = dest.to_string_lossy().to_string();
    }

    let trash_id = store.insert_trash_item(TrashItemInput {
        session_id: before.session_id.as_deref().unwrap_or(""),
        project_id: Some(&before.project_id),
        original_path: &before.path,
        stored_path: &stored_path,
        kind: "delete",
        size: before.size,
        hash: before.content_hash.as_deref(),
        expires_at,
        approval: "session",
        asset_id: Some(&before.id),
    })?;
    if !store.mark_asset_deleted(&before.id, expires_at)? {
        if !stored_path.is_empty() {
            std::fs::rename(&stored_path, &source).ignore_with_log("文件恢复改名");
        }
        store
            .mark_trash_restored(&trash_id)
            .ignore_with_log("回收站恢复标记");
        bail!("资产状态已变化，删除未生效");
    }
    let after = load(store, id)?;
    record(
        store,
        &after,
        "asset.delete",
        json!({
            "from": before.state,
            "to": "deleted",
            "soft_delete": true,
            "window_days": window,
            "expires_at": expires_at,
            "stored_path": stored_path,
            "file_missing": stored_path.is_empty(),
        }),
    );
    Ok(after)
}

/// 申请删除：只登记一条高风险收件箱项，**不动文件**。
///
/// 批准后由 [`apply_approval`] 执行真正的软删除，从而把破坏性动作纳入批准流。
/// 同一资产已有待决申请时返回既有条目（幂等）。
pub fn request_delete(store: &Store, id: &str) -> Result<InboxItemRow> {
    let asset = load(store, id)?;
    if !matches!(asset.state.as_str(), "scratch" | "artifact" | "archived") {
        bail!("资产当前状态不可申请删除：{}", asset.state);
    }
    let pending =
        store.list_inbox_items(Some(&asset.project_id), Some("pending"), Some("risk"), 500)?;
    for item in &pending {
        let same_action =
            item.payload.get("action").and_then(Value::as_str) == Some("asset.delete");
        let same_asset =
            item.payload.get("assetId").and_then(Value::as_str) == Some(asset.id.as_str());
        if same_action && same_asset {
            return Ok(item.clone());
        }
    }
    let window = window_days(store);
    let item = store.create_inbox_item(InboxItemInput {
        project_id: &asset.project_id,
        session_id: asset.session_id.as_deref(),
        kind: "risk",
        title: &format!("申请删除资产：{}", asset.name),
        reason: Some(&format!(
            "删除后移入回收区，{window} 天内可恢复；批准后执行"
        )),
        risk: "high",
        payload: Some(&json!({
            "action": "asset.delete",
            "assetId": asset.id,
            "assetPath": asset.path,
            "assetState": asset.state,
        })),
        source: Some("asset.delete"),
    })?;
    record(
        store,
        &asset,
        "asset.delete.request",
        json!({ "asset_id": asset.id, "inbox_item_id": item.id, "window_days": window }),
    );
    Ok(item)
}

/// 收件箱批准后的副作用：当前只处理「申请删除资产」。
///
/// 返回 `None` 表示该条目与资产无关（调用方无需处理）。
pub fn apply_approval(store: &Store, item: &InboxItemRow) -> Option<Result<AssetRow>> {
    if item.payload.get("action").and_then(Value::as_str) != Some("asset.delete") {
        return None;
    }
    let asset_id = item.payload.get("assetId").and_then(Value::as_str)?;
    let outcome = delete(store, asset_id);
    if let Ok(asset) = &outcome {
        let mut ev = AuditEvent::new(asset.session_id.clone(), "asset.delete.approved");
        ev.path = Some(asset.path.clone());
        ev.approval = Some(crate::permission::Approval::AllowOnce);
        ev.detail = Some(json!({
            "asset_id": asset.id,
            "inbox_item_id": item.id,
            "decided_by": item.decided_by,
        }));
        audit::record(store, ev);
    }
    Some(outcome)
}

/// 恢复：deleted（窗口内）/ archived / tombstone（restorable）→ 活跃或冷归档。
pub fn restore(store: &Store, id: &str) -> Result<AssetRow> {
    let before = load(store, id)?;
    let now = chrono::Utc::now().timestamp_millis();
    let target = match before.state.as_str() {
        "archived" => "scratch",
        "deleted" => {
            if let Some(at) = before.purge_at {
                if now > at {
                    bail!("回收窗口已过，不能回滚；请走墓碑或清除流程");
                }
            }
            "scratch"
        }
        "tombstone" => {
            if !before.restorable {
                bail!("该墓碑已物理清除（L3），不可恢复");
            }
            "archived"
        }
        other => bail!("资产当前状态不可恢复：{other}"),
    };

    if matches!(before.state.as_str(), "deleted" | "tombstone") {
        if let Some((trash_id, stored, original)) = store.latest_trash_for_asset(id)? {
            if !stored.is_empty() && Path::new(&stored).exists() {
                let original_path = Path::new(&original);
                if original_path.exists() {
                    bail!("原路径已存在文件，拒绝覆盖：{original}");
                }
                if let Some(parent) = original_path.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|e| anyhow!("恢复目录 {} 失败：{e}", parent.display()))?;
                }
                move_file(Path::new(&stored), original_path)?;
            }
            store.mark_trash_restored(&trash_id)?;
        }
    }
    if !store.mark_asset_restored(id, target)? {
        bail!("资产状态已变化，恢复未生效");
    }
    let after = load(store, id)?;
    record(
        store,
        &after,
        "asset.restore",
        json!({ "from": before.state, "to": target }),
    );
    Ok(after)
}

/// 回收区根目录：`<data_dir>/trash`。
pub fn trash_root(store: &Store) -> PathBuf {
    store.data_dir().join("trash")
}

pub(crate) fn window_days(store: &Store) -> i64 {
    store
        .settings_get("assets.trashWindowDays")
        .ok()
        .flatten()
        .and_then(|v| v.as_i64())
        .map(|n| n.clamp(1, 30))
        .unwrap_or(TRASH_WINDOW_DEFAULT_DAYS)
}

pub(crate) fn move_file(source: &Path, dest: &Path) -> Result<()> {
    match std::fs::rename(source, dest) {
        Ok(()) => Ok(()),
        Err(_) => {
            // 跨设备时 rename 失败：复制后删除源文件。
            // 先写 `<dest>.part` 临时名，复制成功才改名到位——避免中途失败时
            // 目标位已出现完整副本，与原文件形成「双份」。
            let tmp = PathBuf::from(dest).with_extension("part");
            let copied = std::fs::copy(source, &tmp)
                .map_err(|e| anyhow!("移动失败（{} → {}）：{e}", source.display(), dest.display()));
            if let Err(e) = copied {
                std::fs::remove_file(&tmp).ignore_with_log("清理复制失败的临时文件");
                return Err(e);
            }
            std::fs::rename(&tmp, dest).map_err(|e| {
                let _ = std::fs::remove_file(&tmp);
                anyhow!("移动失败（{} → {}）：{e}", source.display(), dest.display())
            })?;
            std::fs::remove_file(source)
                .map_err(|e| anyhow!("删除源文件 {} 失败：{e}", source.display()))?;
            Ok(())
        }
    }
}
