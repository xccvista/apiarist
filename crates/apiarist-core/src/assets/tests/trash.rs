//! assets 测试：trash。

use super::super::*;
use super::common::*;
use std::path::Path;

#[test]
fn delete_moves_to_trash_and_restore_brings_file_back() {
    let (_root, store, ws) = setup();
    let file = ws.join("deep/out.txt");
    write(&file, "payload");
    let a = register(
        &store,
        "default",
        None,
        file.to_str().unwrap(),
        None,
        None,
        false,
    )
    .unwrap();

    let deleted = delete(&store, &a.id).unwrap();
    assert_eq!(deleted.state, "deleted");
    assert!(!file.exists(), "软删除后原文件应移入回收区");
    let (_, stored, _) = store.latest_trash_for_asset(&a.id).unwrap().unwrap();
    assert!(Path::new(&stored).exists());

    restore(&store, &a.id).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "payload");
    assert_eq!(store.get_asset(&a.id).unwrap().unwrap().state, "scratch");
    assert!(store.latest_trash_for_asset(&a.id).unwrap().is_none());
}

#[test]
fn tombstone_requires_expired_window_and_clear_is_final() {
    let (_root, store, ws) = setup();
    let file = ws.join("old.txt");
    write(&file, "old");
    let a = register(
        &store,
        "default",
        None,
        file.to_str().unwrap(),
        None,
        None,
        true,
    )
    .unwrap();
    delete(&store, &a.id).unwrap();

    // 未过期：不下沉。
    assert_eq!(purge(&store, "default").unwrap(), 0);
    // 人为把回收截止提前，模拟时间流逝。
    {
        let conn = rusqlite::Connection::open(store.data_dir().join("apiarist.db")).unwrap();
        conn.execute(
            "UPDATE assets SET purge_at = 1 WHERE id = ?1",
            rusqlite::params![a.id],
        )
        .unwrap();
    }
    assert_eq!(purge(&store, "default").unwrap(), 1);
    assert_eq!(store.get_asset(&a.id).unwrap().unwrap().state, "tombstone");
    // 保留期未满：拒绝清除。
    assert!(clear(&store, &a.id).is_err());
    {
        let conn = rusqlite::Connection::open(store.data_dir().join("apiarist.db")).unwrap();
        conn.execute(
            "UPDATE assets SET purge_at = 1 WHERE id = ?1",
            rusqlite::params![a.id],
        )
        .unwrap();
    }
    let cleared = clear(&store, &a.id).unwrap();
    assert!(!cleared.restorable);
    assert!(!Path::new(&file).exists());
}
