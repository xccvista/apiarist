//! assets：文本资产内联编辑。

use crate::logging::LogErr;

use crate::state::{AssetRow, Store, TrashItemInput};

use anyhow::Result;

use super::*;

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
    std::fs::create_dir_all(&dir).map_err(|e| anyhow::anyhow!("创建快照目录失败：{e}"))?;
    let mut dest = dir.join(format!("{}-{}.txt", asset.id, now));
    let mut seq = 1;
    while dest.exists() {
        dest = dir.join(format!("{}-{}-{}.txt", asset.id, now, seq));
        seq += 1;
    }
    std::fs::write(&dest, old_body)
        .map_err(|e| anyhow::anyhow!("旧内容快照写入 {} 失败：{e}", dest.display()))?;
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
        .map_err(|e| anyhow::anyhow!("快照登记失败：{e}"))?;
    Ok(stored)
}

/// 文本资产判定：与视图预览口径一致，二进制扩展名一律排除。
pub fn is_text_asset(path: &str, kind: &str) -> bool {
    let lower_path = path.to_ascii_lowercase();
    let lower_kind = kind.to_ascii_lowercase();
    let binary_ext = [
        "png", "jpg", "jpeg", "gif", "webp", "svg", "ico", "zip", "gz", "tar", "exe", "so",
        "dylib", "dll", "bin", "pdf", "doc", "docx", "odt", "parquet", "db", "sqlite",
    ]
    .iter()
    .any(|e| lower_path.ends_with(&format!(".{e}")));
    if binary_ext {
        return false;
    }
    let text_kind = lower_kind.contains("text")
        || lower_kind.contains("markdown")
        || lower_kind.contains("json")
        || lower_kind.contains("code")
        || lower_kind.contains("log")
        || matches!(lower_kind.as_str(), "doc" | "data" | "script");
    let text_ext = [
        "txt", "md", "markdown", "json", "jsonl", "yaml", "yml", "toml", "rs", "ts", "tsx", "js",
        "jsx", "py", "go", "c", "h", "cpp", "hpp", "java", "kt", "rb", "sh", "bash", "zsh", "ps1",
        "html", "css", "xml", "csv", "tsv", "sql", "ini", "cfg", "conf", "log", "env",
    ]
    .iter()
    .any(|e| lower_path.ends_with(&format!(".{e}")));
    text_kind || text_ext
}

/// 文本资产编辑：写意图 → 落盘 → 更新账本 → 审计。
pub fn update_text(store: &Store, id: &str, body: &str, editor: &str) -> Result<AssetRow> {
    let before = load(store, id)?;
    if !matches!(before.state.as_str(), "scratch" | "artifact") {
        anyhow::bail!("归档/回收区资产只读，请先恢复（当前 {}）", before.state);
    }
    if let Some(sid) = before.session_id.as_deref() {
        if let Some(s) = store.get_session(sid)? {
            if s.status != "active" {
                anyhow::bail!("会话已结束，资产只读；请先恢复会话");
            }
        }
    }
    if !is_text_asset(&before.path, &before.kind) {
        anyhow::bail!("非文本资产不支持编辑: {}", before.path);
    }
    if body.len() > MAX_INLINE_EDIT_BYTES {
        anyhow::bail!("文本资产过大（>2MB），不支持内联编辑");
    }
    let path = std::path::Path::new(&before.path);
    if !path.is_file() {
        anyhow::bail!("资产文件不存在: {}", before.path);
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
            anyhow::bail!("资产正被 {holder_session} 编辑（写意图冲突，队列位置 {queue_position}）")
        }
    };
    let old = std::fs::read_to_string(path).ok();
    // 覆盖前把旧内容快照进回收区：覆盖不可逆，快照失败即中止写入（快照是硬约束）。
    let mut snapshot_path = String::new();
    if let Some(old_body) = old.as_deref() {
        match snapshot_old(store, &before, old_body) {
            Ok(p) => snapshot_path = p,
            Err(e) => {
                store.abort_write_intent(&intent_id).ok();
                return Err(e);
            }
        }
    }
    if let Err(e) = std::fs::write(path, body) {
        store.abort_write_intent(&intent_id).ok();
        anyhow::bail!("写入资产文件失败（{}）：{e}", path.display());
    }
    let hash = crate::audit::sha256_hex(body.as_bytes());
    let size = body.len() as i64;
    if let Err(e) = store.update_asset_content(id, size, &hash) {
        if let Some(old) = old {
            std::fs::write(path, old).ignore_with_log("文件回滚写入");
        }
        store.abort_write_intent(&intent_id).ok();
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
    ev.hash_after = Some(hash);
    ev.detail = Some(serde_json::json!({
        "asset_id": after.id,
        "project_id": after.project_id,
        "editor": editor,
        "write_intent_id": intent_id,
        "size_before": before.size,
        "size_after": size,
        "text_edit": true,
        "snapshot_path": snapshot_path,
    }));
    crate::audit::record(store, ev);
    Ok(after)
}
