//! 快照生命周期测试：锁定冻结 / dirty 跟踪 / 重新派生 / 撤销留史。

use super::super::*;
use super::setup;

#[test]
fn snapshot_freezes_docs_and_dirty_flag_tracks_edits() {
    let (_dir, store, spec) = setup();
    let s1 = create_source(&store, "default", &spec, "a.md", None, "v1").unwrap();
    let s2 = create_source(&store, "default", &spec, "b.md", None, "b1").unwrap();

    let snap = lock(&store, "default", &spec, "tester", Some("首次"), false).unwrap();
    assert_eq!(snap.seq, 1);
    assert_eq!(snap.status, "locked");
    assert_eq!(snap.doc_count, 2);
    assert!(snap.content_hash.len() == 64);
    assert!(!store.get_kn_source(&s1.id).unwrap().unwrap().dirty);
    assert_eq!(store.list_kn_snapshot_docs(&snap.id).unwrap().len(), 2);

    // 源文档可继续编辑：只标 dirty，快照内容不变。
    update_source(&store, &s2.id, "b2").unwrap();
    let src = store.get_kn_source(&s2.id).unwrap().unwrap();
    assert!(src.dirty);
    let frozen = store.list_kn_snapshot_docs(&snap.id).unwrap();
    assert_eq!(frozen.iter().find(|d| d.name == "b.md").unwrap().body, "b1");

    // 已有 locked 时拒绝再次锁定。
    assert!(lock(&store, "default", &spec, "tester", None, false).is_err());
    // 重新派生：旧快照 superseded，seq+1。
    let next = lock(&store, "default", &spec, "tester", None, true).unwrap();
    assert_eq!(next.seq, 2);
    assert_eq!(
        store.get_kn_snapshot(&snap.id).unwrap().unwrap().status,
        "superseded"
    );
    assert!(!store.get_kn_source(&s2.id).unwrap().unwrap().dirty);
}

#[test]
fn revoke_keeps_history_and_requires_locked_snapshot() {
    let (_dir, store, spec) = setup();
    create_source(&store, "default", &spec, "a.md", None, "x").unwrap();
    let snap = lock(&store, "default", &spec, "tester", None, false).unwrap();
    let revoked = revoke(&store, &snap.id, Some("改方向")).unwrap();
    assert_eq!(revoked.status, "revoked");
    assert_eq!(revoked.seq, snap.seq, "撤销不删除、不改 seq");
    assert!(
        revoke(&store, &snap.id, None).is_err(),
        "已撤销不能再次撤销"
    );
    // 撤销后可重新锁定，seq 继续前进。
    let again = lock(&store, "default", &spec, "tester", None, false).unwrap();
    assert_eq!(again.seq, 2);
}
