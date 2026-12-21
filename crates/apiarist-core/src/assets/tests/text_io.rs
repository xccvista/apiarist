//! assets 测试：带摘要读取与带 expectedHash 保存（外部写入冲突）。

use super::super::*;
use super::common::*;
use rusqlite::params;

pub(super) fn registered_text_asset(store: &Store, ws: &std::path::Path, body: &str) -> AssetRow {
    let file = ws.join("notes.txt");
    write(&file, body);
    register(
        store,
        "default",
        None,
        file.to_str().unwrap(),
        None,
        None,
        false,
    )
    .unwrap()
}

pub(super) fn asset_update_audits(store: &Store) -> Vec<serde_json::Value> {
    let filter = crate::state::AuditFilter {
        action: Some("asset.update"),
        limit: 20,
        ..Default::default()
    };
    store
        .list_audit_events(&filter)
        .unwrap()
        .into_iter()
        .map(|e| e.detail)
        .collect()
}

#[test]
fn read_text_returns_disk_content_and_hash_without_side_effects() {
    let (_root, store, ws) = setup();
    let a = registered_text_asset(&store, &ws, "你好 world");
    let audits_before = asset_update_audits(&store).len();
    let text = read_text(&store, &a.id).unwrap();
    assert_eq!(text.asset_id, a.id);
    assert_eq!(text.path, a.path);
    assert_eq!(text.content, "你好 world");
    assert_eq!(
        text.content_hash,
        crate::audit::sha256_hex("你好 world".as_bytes())
    );
    assert_eq!(text.updated_at, a.updated_at);
    assert_eq!(asset_update_audits(&store).len(), audits_before);
    let after = store.get_asset(&a.id).unwrap().unwrap();
    assert_eq!(after.content_hash, a.content_hash, "读取不得改库");
}

#[test]
fn read_text_reflects_external_rewrite_instead_of_stale_db_hash() {
    let (_root, store, ws) = setup();
    let a = registered_text_asset(&store, &ws, "v1");
    write(&ws.join("notes.txt"), "外部版本");
    let text = read_text(&store, &a.id).unwrap();
    assert_eq!(text.content, "外部版本");
    assert_eq!(
        text.content_hash,
        crate::audit::sha256_hex("外部版本".as_bytes())
    );
    assert_ne!(
        Some(text.content_hash.as_str()),
        a.content_hash.as_deref(),
        "返回的应是磁盘当前摘要而非过期库摘要"
    );
}

#[test]
fn read_text_rejects_binary_missing_deleted_oversized_and_non_utf8() {
    let (_root, store, ws) = setup();
    let bin = ws.join("pic.png");
    write(&bin, "not really a png");
    let bin_asset = register(
        &store,
        "default",
        None,
        bin.to_str().unwrap(),
        None,
        None,
        false,
    )
    .unwrap();
    let err = read_text(&store, &bin_asset.id).unwrap_err().to_string();
    assert!(err.contains("非文本资产不支持读取"), "{err}");

    let a = registered_text_asset(&store, &ws, "v1");
    std::fs::remove_file(ws.join("notes.txt")).unwrap();
    let err = read_text(&store, &a.id).unwrap_err().to_string();
    assert!(err.contains("资产文件不存在"), "{err}");

    write(&ws.join("notes.txt"), "v1");
    store
        .conn()
        .execute(
            "UPDATE assets SET state = 'tombstone' WHERE id = ?1",
            params![a.id],
        )
        .unwrap();
    let err = read_text(&store, &a.id).unwrap_err().to_string();
    assert!(err.contains("已删除或进入墓碑"), "{err}");

    let big = ws.join("big.txt");
    write(&big, &"a".repeat(MAX_INLINE_EDIT_BYTES + 1));
    let big_asset = register(
        &store,
        "default",
        None,
        big.to_str().unwrap(),
        None,
        None,
        false,
    )
    .unwrap();
    let err = read_text(&store, &big_asset.id).unwrap_err().to_string();
    assert!(err.contains("不支持读取"), "{err}");

    let raw = ws.join("raw.txt");
    std::fs::write(&raw, [0xff_u8, 0xfe, 0xfd]).unwrap();
    let raw_asset = register(
        &store,
        "default",
        None,
        raw.to_str().unwrap(),
        None,
        None,
        false,
    )
    .unwrap();
    let err = read_text(&store, &raw_asset.id).unwrap_err().to_string();
    assert!(err.contains("不是 UTF-8 文本"), "{err}");
}
