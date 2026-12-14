//! assets 测试：文本内联编辑（覆盖前快照 / 写意图冲突）。

use super::super::*;
use super::common::*;
use std::path::Path;

fn registered_text_asset(store: &Store, ws: &std::path::Path, body: &str) -> AssetRow {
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

#[test]
fn overwrite_snapshots_old_content_into_trash_before_write() {
    let (_root, store, ws) = setup();
    let a = registered_text_asset(&store, &ws, "旧内容");

    update_text(&store, &a.id, "新内容", "tester").unwrap();

    let events = store.list_asset_events(&a.id, 50).unwrap();
    let snap = events
        .iter()
        .find(|e| e.action == "asset.update.snapshot")
        .expect("覆盖前应补记 asset.update.snapshot 资产事件");
    let stored = snap
        .detail
        .as_ref()
        .unwrap()
        .get("snapshot_path")
        .unwrap()
        .as_str()
        .unwrap();
    assert!(Path::new(stored).exists(), "快照文件应已落盘");
    assert_eq!(std::fs::read_to_string(stored).unwrap(), "旧内容");
    assert_eq!(
        std::fs::read_to_string(ws.join("notes.txt")).unwrap(),
        "新内容"
    );
    // 快照进入 trash 账本（kind=edit-snapshot），后续删除时的恢复查询可见；
    // restore 因原路径已有新文件会拒绝覆盖（delete.rs 防御）。
    let (_, snap_stored, _) = store
        .latest_trash_for_asset(&a.id)
        .unwrap()
        .expect("快照应进入 trash 账本");
    assert_eq!(snap_stored, stored);
}

#[test]
fn write_intent_conflict_blocks_second_editor() {
    let (_root, store, ws) = setup();
    let a = registered_text_asset(&store, &ws, "v1");

    // 另一会话先行占坑（pending 持有者）。
    store
        .claim_write_intent("holder-session", &a.path, None, None)
        .unwrap();

    let err = update_text(&store, &a.id, "v2", "another-session").unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("写意图冲突"), "冲突应给出写意图文案：{msg}");
    assert_eq!(
        std::fs::read_to_string(ws.join("notes.txt")).unwrap(),
        "v1",
        "冲突时不得写入文件"
    );
}
