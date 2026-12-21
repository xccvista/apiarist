//! assets：文本资产读写契约（ADR 0039 D3/D6：带摘要读取与带 expectedHash 保存）。

use crate::logging::LogErr;
use crate::state::{AssetRow, Store, TrashItemInput};

use anyhow::{anyhow, bail, Result};
use serde::Serialize;

use super::*;

/// `asset/read` 的返回：磁盘当前正文与摘要（不取可能过期的库内摘要）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AssetText {
    pub asset_id: String,
    pub path: String,
    pub content: String,
    pub content_hash: String,
    pub updated_at: i64,
}

/// `asset/save` 的结果：保存成功或外部写入冲突（冲突是正常结果，不是错误帧）。
#[derive(Debug, Clone)]
pub enum SaveResult {
    Saved {
        asset: Box<AssetRow>,
        content_hash: String,
    },
    Conflict {
        current_hash: String,
    },
}

/// 覆盖前旧内容快照：写入回收区（kind=`edit-snapshot`），使旧版本可追溯。
/// 返回快照文件的落盘路径。
///
/// 文件留在原路径（资产仍是活跃状态），所以不进 `assets` 子目录，
/// 避免与「删除待恢复」的存放文件混在同一前缀下。
///
/// ⚠️ 同时写 `trash_items` 账本（`asset_id` 指向本资产）——这会进入
/// `latest_trash_for_asset` 的查询范围。`restore` 对该路径已有双重防御：
/// 原路径存在文件即拒绝覆盖；恢复动作本身也会把快照标记为已消费。
fn snapshot_old(store: &Store, asset: &AssetRow, old_body: &str) -> Result<String> {
    let window = window_days(store);
    let now = chrono::Utc::now().timestamp_millis();
    let dir = trash_root(store).join("edits");
    std::fs::create_dir_all(&dir).map_err(|e| anyhow!("创建快照目录失败：{e}"))?;
    let mut dest = dir.join(format!("{}-{}.txt", asset.id, now));
    let mut seq = 1;
    while dest.exists() {
        dest = dir.join(format!("{}-{}-{}.txt", asset.id, now, seq));
        seq += 1;
    }
    std::fs::write(&dest, old_body)
        .map_err(|e| anyhow!("旧内容快照写入 {} 失败：{e}", dest.display()))?;
    let stored = dest.to_string_lossy().to_string();
    store
        .insert_trash_item(TrashItemInput {
            session_id: asset.session_id.as_deref().unwrap_or(""),
            project_id: Some(&asset.project_id),
            original_path: &asset.path,
            stored_path: &stored,
            kind: "edit-snapshot",
            size: old_body.len() as i64,
            hash: asset.content_hash.as_deref(),
            expires_at: now + window * DAY_MS,
            approval: "session",
            asset_id: Some(&asset.id),
        })
        .map_err(|e| anyhow!("快照登记失败：{e}"))?;
    Ok(stored)
}

fn validate_expected_hash(expected: &str) -> Result<()> {
    let valid = expected.len() == 64
        && expected
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if !valid {
        bail!("缺少或无效的 expectedHash（请先读取当前内容摘要）");
    }
    Ok(())
}

fn check_writable(store: &Store, asset: &AssetRow, body_len: usize) -> Result<()> {
    if !matches!(asset.state.as_str(), "scratch" | "artifact") {
        bail!("归档/回收区资产只读，请先恢复（当前 {}）", asset.state);
    }
    if let Some(sid) = asset.session_id.as_deref() {
        if let Some(s) = store.get_session(sid)? {
            if s.status != "active" {
                bail!("会话已结束，资产只读；请先恢复会话");
            }
        }
    }
    if !is_text_asset(&asset.path, &asset.kind) {
        bail!("非文本资产不支持编辑: {}", asset.path);
    }
    if body_len > MAX_INLINE_EDIT_BYTES {
        bail!("文本资产过大（>2MB），不支持内联编辑");
    }
    if !std::path::Path::new(&asset.path).is_file() {
        bail!("资产文件不存在: {}", asset.path);
    }
    Ok(())
}

/// 读取文本资产正文与**磁盘当前内容**摘要；只读，不写库、不写审计。
pub fn read_text(store: &Store, id: &str) -> Result<AssetText> {
    let asset = load(store, id)?;
    if matches!(asset.state.as_str(), "deleted" | "tombstone") {
        bail!("资产已删除或进入墓碑，不能读取: {}", asset.path);
    }
    if !is_text_asset(&asset.path, &asset.kind) {
        bail!("非文本资产不支持读取: {}", asset.path);
    }
    let path = std::path::Path::new(&asset.path);
    if !path.is_file() {
        bail!("资产文件不存在: {}", asset.path);
    }
    let bytes =
        std::fs::read(path).map_err(|e| anyhow!("读取资产文件失败（{}）：{e}", path.display()))?;
    if bytes.len() > MAX_INLINE_EDIT_BYTES {
        bail!("文本资产过大（>2MB），不支持读取");
    }
    let content_hash = crate::audit::sha256_hex(&bytes);
    let content =
        String::from_utf8(bytes).map_err(|_| anyhow!("文件不是 UTF-8 文本: {}", asset.path))?;
    Ok(AssetText {
        asset_id: asset.id,
        path: asset.path,
        content,
        content_hash,
        updated_at: asset.updated_at,
    })
}

/// 带基准摘要保存：磁盘当前内容摘要与 `expected_hash` 不一致时返回冲突且不写入。
pub fn save_text(
    store: &Store,
    id: &str,
    body: &str,
    editor: &str,
    expected_hash: &str,
) -> Result<SaveResult> {
    write_text(store, id, body, editor, Some(expected_hash))
}

/// 共享写入链路：写意图 → 旧内容快照 → 落盘 → 更新账本 → 审计。
///
/// `expected_hash` 为 `None` 时不校验磁盘摘要（旧 `asset/update` 行为）。
pub(super) fn write_text(
    store: &Store,
    id: &str,
    body: &str,
    editor: &str,
    expected_hash: Option<&str>,
) -> Result<SaveResult> {
    if let Some(expected) = expected_hash {
        validate_expected_hash(expected)?;
    }
    let before = load(store, id)?;
    check_writable(store, &before, body.len())?;
    let path = std::path::Path::new(&before.path);
    let old_bytes =
        std::fs::read(path).map_err(|e| anyhow!("读取资产文件失败（{}）：{e}", path.display()))?;
    let old_hash = crate::audit::sha256_hex(&old_bytes);
    if let Some(expected) = expected_hash {
        if old_hash != expected {
            return Ok(SaveResult::Conflict {
                current_hash: old_hash,
            });
        }
    }
    let intent_id = match store.claim_write_intent(
        editor,
        &before.path,
        before.content_hash.as_deref(),
        None,
    )? {
        crate::state::WriteIntentClaim::Granted(row) => row.id,
        crate::state::WriteIntentClaim::Conflict {
            holder_session,
            queue_position,
            ..
        } => {
            bail!("资产正被 {holder_session} 编辑（写意图冲突，队列位置 {queue_position}）")
        }
    };
    let old = String::from_utf8(old_bytes).ok();
    // 覆盖前把旧内容快照进回收区：覆盖不可逆，快照失败即中止写入（快照是硬约束）。
    let mut snapshot_path = String::new();
    if let Some(old_body) = old.as_deref() {
        match snapshot_old(store, &before, old_body) {
            Ok(p) => snapshot_path = p,
            Err(e) => {
                store
                    .abort_write_intent(&intent_id)
                    .ignore_with_log("中止写意图失败");
                return Err(e);
            }
        }
    }
    if let Err(e) = std::fs::write(path, body) {
        store
            .abort_write_intent(&intent_id)
            .ignore_with_log("中止写意图失败");
        bail!("写入资产文件失败（{}）：{e}", path.display());
    }
    let hash = crate::audit::sha256_hex(body.as_bytes());
    let size = body.len() as i64;
    if let Err(e) = store.update_asset_content(id, size, &hash) {
        if let Some(old) = old {
            std::fs::write(path, old).ignore_with_log("文件回滚写入");
        }
        store
            .abort_write_intent(&intent_id)
            .ignore_with_log("中止写意图失败");
        return Err(e);
    }
    store.commit_write_intent(&intent_id)?;
    let after = load(store, id)?;
    // 资产事件台账补记快照位置（record 走审计，快照路径放资产时间线便于追溯）。
    if !snapshot_path.is_empty() {
        store
            .append_asset_event(
                &after.id,
                "asset.update.snapshot",
                Some(&serde_json::json!({ "snapshot_path": snapshot_path })),
            )
            .ignore_with_log("快照位置补记失败");
    }
    let mut ev = crate::audit::AuditEvent::new(after.session_id.clone(), "asset.update");
    ev.path = Some(after.path.clone());
    ev.hash_before = before.content_hash.clone();
    ev.hash_after = Some(hash.clone());
    let mut detail = serde_json::json!({
        "asset_id": after.id,
        "project_id": after.project_id,
        "editor": editor,
        "write_intent_id": intent_id,
        "size_before": before.size,
        "size_after": size,
        "text_edit": true,
        "snapshot_path": snapshot_path,
    });
    if let Some(expected) = expected_hash {
        if let Some(obj) = detail.as_object_mut() {
            obj.insert("mode".into(), serde_json::json!("save"));
            obj.insert("expected_hash".into(), serde_json::json!(expected));
        }
    }
    ev.detail = Some(detail);
    crate::audit::record(store, ev);
    Ok(SaveResult::Saved {
        asset: Box::new(after),
        content_hash: hash,
    })
}
