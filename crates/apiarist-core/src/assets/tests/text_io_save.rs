//! assets 测试：带 expectedHash 保存、冲突、守卫与旧入口兼容。

use super::super::*;
use super::common::*;
use super::text_io::{asset_update_audits, registered_text_asset};
use rusqlite::params;

#[test]
fn save_text_writes_snapshots_audits_and_returns_new_hash() {
    let (_root, store, ws) = setup();
    let a = registered_text_asset(&store, &ws, "旧内容");
    let text = read_text(&store, &a.id).unwrap();

    let outcome = save_text(&store, &a.id, "新内容", "tester", &text.content_hash).unwrap();
    let SaveResult::Saved {
        asset,
        content_hash,
    } = outcome
    else {
        panic!("摘要一致时应保存成功");
    };
    let new_hash = crate::audit::sha256_hex("新内容".as_bytes());
    assert_eq!(content_hash, new_hash);
    assert_eq!(asset.content_hash.as_deref(), Some(new_hash.as_str()));
    assert_eq!(asset.size, "新内容".len() as i64);
    assert_eq!(
        std::fs::read_to_string(ws.join("notes.txt")).unwrap(),
        "新内容"
    );
    let (_, stored, _) = store
        .latest_trash_for_asset(&a.id)
        .unwrap()
        .expect("保存成功应留下旧内容快照");
    assert_eq!(std::fs::read_to_string(stored).unwrap(), "旧内容");

    let audits = asset_update_audits(&store);
    assert_eq!(audits.len(), 1);
    assert_eq!(audits[0]["mode"], "save");
    assert_eq!(audits[0]["expected_hash"], text.content_hash);
    assert_eq!(audits[0]["editor"], "tester");
}

#[test]
fn save_text_conflict_returns_current_hash_and_never_overwrites() {
    let (_root, store, ws) = setup();
    let a = registered_text_asset(&store, &ws, "v1");
    let text = read_text(&store, &a.id).unwrap();
    write(&ws.join("notes.txt"), "外部 v2");

    let outcome = save_text(&store, &a.id, "我的草稿", "tester", &text.content_hash).unwrap();
    let SaveResult::Conflict { current_hash } = outcome else {
        panic!("外部改写后应返回冲突");
    };
    assert_eq!(current_hash, crate::audit::sha256_hex("外部 v2".as_bytes()));
    assert_eq!(
        std::fs::read_to_string(ws.join("notes.txt")).unwrap(),
        "外部 v2",
        "冲突不得覆盖外部内容"
    );
    assert!(asset_update_audits(&store).is_empty(), "冲突不写保存审计");
    assert!(
        store.latest_trash_for_asset(&a.id).unwrap().is_none(),
        "冲突不落旧内容快照"
    );
    let db = store.get_asset(&a.id).unwrap().unwrap();
    assert_eq!(db.content_hash, a.content_hash, "冲突不改账本摘要");
}

#[test]
fn save_text_rejects_missing_or_malformed_expected_hash() {
    let (_root, store, ws) = setup();
    let a = registered_text_asset(&store, &ws, "v1");
    let upper = "A".repeat(64);
    for bad in ["", "abc", &upper, &"g".repeat(64)] {
        let err = save_text(&store, &a.id, "x", "tester", bad)
            .unwrap_err()
            .to_string();
        assert!(err.contains("expectedHash"), "输入 {bad:?} 实际：{err}");
    }
    assert_eq!(std::fs::read_to_string(ws.join("notes.txt")).unwrap(), "v1");
    assert!(asset_update_audits(&store).is_empty());
}

#[test]
fn save_text_enforces_asset_state_and_session_guards() {
    let (_root, store, ws) = setup();
    let a = registered_text_asset(&store, &ws, "v1");
    let hash = read_text(&store, &a.id).unwrap().content_hash;
    archive(&store, &a.id).unwrap();
    let err = save_text(&store, &a.id, "v2", "tester", &hash)
        .unwrap_err()
        .to_string();
    assert!(err.contains("只读"), "{err}");

    let sid = store
        .create_session("s1", None, None, None, Some("default"), "main")
        .unwrap()
        .id;
    let file = ws.join("session.txt");
    write(&file, "v1");
    let b = register(
        &store,
        "default",
        Some(&sid),
        file.to_str().unwrap(),
        None,
        None,
        false,
    )
    .unwrap();
    let hash_b = read_text(&store, &b.id).unwrap().content_hash;
    store
        .conn()
        .execute(
            "UPDATE sessions SET status = 'ended' WHERE id = ?1",
            params![sid],
        )
        .unwrap();
    let err = save_text(&store, &b.id, "v2", "tester", &hash_b)
        .unwrap_err()
        .to_string();
    assert!(err.contains("会话已结束"), "{err}");
}

#[test]
fn save_text_surfaces_write_intent_conflict_and_external_deletion() {
    let (_root, store, ws) = setup();
    let a = registered_text_asset(&store, &ws, "v1");
    let hash = read_text(&store, &a.id).unwrap().content_hash;
    store
        .claim_write_intent("holder-session", &a.path, None, None)
        .unwrap();
    let err = save_text(&store, &a.id, "v2", "tester", &hash)
        .unwrap_err()
        .to_string();
    assert!(err.contains("写意图冲突"), "{err}");
    assert_eq!(std::fs::read_to_string(ws.join("notes.txt")).unwrap(), "v1");

    let b = registered_text_asset(&store, &ws, "v1");
    let hash_b = read_text(&store, &b.id).unwrap().content_hash;
    std::fs::remove_file(ws.join("notes.txt")).unwrap();
    let err = save_text(&store, &b.id, "v2", "tester", &hash_b)
        .unwrap_err()
        .to_string();
    assert!(err.contains("资产文件不存在"), "{err}");
    assert!(!ws.join("notes.txt").exists(), "缺失文件不应被重建");
}

#[test]
fn save_text_rejects_oversized_body() {
    let (_root, store, ws) = setup();
    let a = registered_text_asset(&store, &ws, "v1");
    let hash = read_text(&store, &a.id).unwrap().content_hash;
    let body = "x".repeat(MAX_INLINE_EDIT_BYTES + 1);
    let err = save_text(&store, &a.id, &body, "tester", &hash)
        .unwrap_err()
        .to_string();
    assert!(err.contains("过大"), "{err}");
    assert_eq!(std::fs::read_to_string(ws.join("notes.txt")).unwrap(), "v1");
}

#[test]
fn legacy_update_text_still_overwrites_without_hash_guard() {
    let (_root, store, ws) = setup();
    let a = registered_text_asset(&store, &ws, "v1");
    write(&ws.join("notes.txt"), "外部 v2");
    let updated = update_text(&store, &a.id, "旧入口 v3", "tester").unwrap();
    assert_eq!(
        std::fs::read_to_string(ws.join("notes.txt")).unwrap(),
        "旧入口 v3"
    );
    assert_eq!(
        updated.content_hash.as_deref(),
        Some(crate::audit::sha256_hex("旧入口 v3".as_bytes()).as_str())
    );
    let audits = asset_update_audits(&store);
    assert_eq!(audits.len(), 1);
    assert!(
        audits[0].get("mode").is_none(),
        "旧入口审计 detail 不应新增 mode 字段"
    );
}

#[test]
fn empty_file_roundtrips_with_sha256_of_empty_bytes() {
    let (_root, store, ws) = setup();
    let a = registered_text_asset(&store, &ws, "");
    let text = read_text(&store, &a.id).unwrap();
    assert_eq!(text.content, "");
    assert_eq!(text.content_hash, crate::audit::sha256_hex(b""));
    let outcome = save_text(&store, &a.id, "x", "tester", &text.content_hash).unwrap();
    assert!(matches!(outcome, SaveResult::Saved { .. }));
}
