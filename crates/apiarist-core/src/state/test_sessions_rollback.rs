//! 状态库测试：会话回滚（D3 /rewind，v32 file_snapshots）。

use super::tests_common::{temp_dir, TempDir};
use crate::state::*;

fn fixture() -> (TempDir, Store) {
    let dir = temp_dir();
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    store.ensure_default_project().unwrap();
    (dir, store)
}

fn new_session(store: &Store) -> String {
    store
        .create_session("回滚测试", None, None, None, Some("default"), "main")
        .unwrap()
        .id
}

#[test]
fn delete_messages_from_removes_suffix_and_keeps_prefix() {
    let (_dir, store) = fixture();
    let s = new_session(&store);
    for i in 0..5 {
        store
            .add_message(&s, "user", &format!("m{i}"), None)
            .unwrap();
    }

    let deleted = store.delete_messages_from(&s, 3).unwrap();

    assert_eq!(deleted, 3, "revision 3~5 应被删除");
    let left = store.list_messages(&s, None).unwrap();
    assert_eq!(
        left.iter().map(|m| m.content.as_str()).collect::<Vec<_>>(),
        vec!["m0", "m1"],
        "回滚点之前的前缀必须原样保留"
    );
}

#[test]
fn file_snapshot_anchors_to_current_max_revision() {
    let (_dir, store) = fixture();
    let s = new_session(&store);
    store.add_message(&s, "user", "u1", None).unwrap();
    store.add_message(&s, "assistant", "a1", None).unwrap();
    store
        .record_file_snapshot(&s, "/p/a.txt", "/trash/a.txt")
        .unwrap();
    store.add_message(&s, "user", "u2", None).unwrap();
    store
        .record_file_snapshot(&s, "/p/b.txt", "/trash/b.txt")
        .unwrap();

    let snaps = store.list_file_snapshots(&s, 0).unwrap();

    assert_eq!(snaps.len(), 2);
    assert_eq!(snaps[0].path, "/p/b.txt", "台账按 revision 降序");
    assert_eq!(snaps[0].revision, 3, "第二条快照锚定登记时的最大 revision");
    assert_eq!(snaps[1].path, "/p/a.txt");
    assert_eq!(snaps[1].revision, 2);
    let only_new = store.list_file_snapshots(&s, 3).unwrap();
    assert_eq!(only_new.len(), 1, "from_revision 过滤掉更早的快照");
}

#[test]
fn rewind_points_lists_user_messages_in_revision_order() {
    let (_dir, store) = fixture();
    let s = new_session(&store);
    store.add_message(&s, "user", "第一问", None).unwrap();
    store.add_message(&s, "assistant", "回答", None).unwrap();
    store.add_message(&s, "user", "第二问", None).unwrap();

    let points = store.rewind_points(&s).unwrap();

    assert_eq!(points.len(), 2, "只有用户消息算可回滚边界");
    assert_eq!(points[0].content, "第一问");
    assert_eq!(points[0].revision, 1);
    assert_eq!(points[1].revision, 3, "revision 升序且跳过 assistant 行");
}

#[test]
fn compaction_clears_file_snapshots() {
    let (_dir, store) = fixture();
    let s = new_session(&store);
    store.add_message(&s, "user", "旧历史", None).unwrap();
    store
        .record_file_snapshot(&s, "/p/a.txt", "/trash/a.txt")
        .unwrap();

    store.replace_with_summary(&s, "摘要").unwrap();

    let snaps = store.list_file_snapshots(&s, 0).unwrap();
    assert!(
        snaps.is_empty(),
        "压缩后 revision 从 1 重开，旧快照必须清空防止锚点错位"
    );
}

#[test]
fn delete_messages_from_clears_snapshots_at_or_after_target() {
    let (_dir, store) = fixture();
    let s = new_session(&store);
    store.add_message(&s, "user", "u1", None).unwrap();
    store
        .record_file_snapshot(&s, "/p/a.txt", "/trash/a1")
        .unwrap();
    store.add_message(&s, "user", "u2", None).unwrap();
    store
        .record_file_snapshot(&s, "/p/b.txt", "/trash/b2")
        .unwrap();
    store.add_message(&s, "user", "u3", None).unwrap();
    store
        .record_file_snapshot(&s, "/p/c.txt", "/trash/c3")
        .unwrap();

    store.delete_messages_from(&s, 2).unwrap();

    let left = store.list_file_snapshots(&s, 0).unwrap();
    assert_eq!(left.len(), 1, "回滚区间内的快照行随消息同事务清掉");
    assert_eq!(left[0].path, "/p/a.txt", "回滚点之前的快照保留");
}

#[test]
fn delete_session_removes_file_snapshots() {
    let (_dir, store) = fixture();
    let s = new_session(&store);
    store.add_message(&s, "user", "u1", None).unwrap();
    store
        .record_file_snapshot(&s, "/p/a.txt", "/trash/a.txt")
        .unwrap();

    assert!(store.delete_session(&s).unwrap());

    let snaps = store.list_file_snapshots(&s, 0).unwrap();
    assert!(snaps.is_empty(), "会话删除不留下孤儿快照行");
}
