//! assets 测试：lifecycle。

use super::super::*;
use super::common::*;

#[test]
fn asset_state_machine_and_references() {
    let (_root, store, ws) = setup();
    let file = ws.join("a.py");
    write(&file, "print(1)");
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

    // 被引用 → artifact；重复引用不重复计数。
    assert!(add_ref(&store, &a.id, "session", "s1", None)
        .unwrap()
        .is_some());
    let after = store.get_asset(&a.id).unwrap().unwrap();
    assert_eq!(after.state, "artifact");
    assert_eq!(after.ref_count, 1);
    assert!(add_ref(&store, &a.id, "session", "s1", None)
        .unwrap()
        .is_none());
    assert_eq!(store.get_asset(&a.id).unwrap().unwrap().ref_count, 1);

    // artifact 可冷归档，再恢复。
    archive(&store, &a.id).unwrap();
    assert_eq!(store.get_asset(&a.id).unwrap().unwrap().state, "archived");
    restore(&store, &a.id).unwrap();
    assert_eq!(store.get_asset(&a.id).unwrap().unwrap().state, "scratch");
}

#[test]
fn ending_session_archives_scratch_but_not_artifacts() {
    let (_root, store, ws) = setup();
    let session = store
        .create_session("验收会话", None, None, None, Some("default"), "main")
        .unwrap();
    let scratch_file = ws.join("scratch.txt");
    let artifact_file = ws.join("artifact.txt");
    write(&scratch_file, "s");
    write(&artifact_file, "a");
    let scratch = register(
        &store,
        "default",
        Some(&session.id),
        scratch_file.to_str().unwrap(),
        None,
        None,
        false,
    )
    .unwrap();
    let artifact = register(
        &store,
        "default",
        Some(&session.id),
        artifact_file.to_str().unwrap(),
        None,
        None,
        true,
    )
    .unwrap();

    store.close_session(&session.id).unwrap();
    let n = archive_session_scratch(&store, &session.id).unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        store.get_asset(&scratch.id).unwrap().unwrap().state,
        "archived"
    );
    assert_eq!(
        store.get_asset(&artifact.id).unwrap().unwrap().state,
        "artifact"
    );
}
