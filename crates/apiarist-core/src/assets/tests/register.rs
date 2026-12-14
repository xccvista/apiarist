//! assets 测试：register。

use super::super::*;
use super::common::*;

#[test]
fn register_is_idempotent_and_classifies_kind() {
    let (_root, store, ws) = setup();
    let file = ws.join("notes.md");
    write(&file, "hello");
    let a = register(
        &store,
        "default",
        None,
        file.to_str().unwrap(),
        None,
        Some("说明"),
        false,
    )
    .unwrap();
    assert_eq!(a.kind, "doc");
    assert_eq!(a.state, "scratch");
    assert_eq!(a.size, 5);

    let again = register(
        &store,
        "default",
        None,
        file.to_str().unwrap(),
        None,
        Some("说明"),
        true,
    )
    .unwrap();
    assert_eq!(again.id, a.id, "同一路径重复登记返回既有资产");
    assert_eq!(again.state, "scratch", "重复登记不改既有状态");

    assert!(register(&store, "default", None, "relative.md", None, None, false).is_err());
}

#[test]
fn project_root_containment_is_enforced() {
    let (_root, store, ws) = setup();
    let project_root = ws.join("proj");
    std::fs::create_dir_all(&project_root).unwrap();
    let project = store
        .create_project("受控项目", Some(project_root.to_str().unwrap()))
        .unwrap();
    let inside = project_root.join("a.txt");
    let outside = ws.join("outside.txt");
    write(&inside, "in");
    write(&outside, "out");
    assert!(register(
        &store,
        &project.id,
        None,
        inside.to_str().unwrap(),
        None,
        None,
        false
    )
    .is_ok());
    assert!(register(
        &store,
        &project.id,
        None,
        outside.to_str().unwrap(),
        None,
        None,
        false
    )
    .is_err());
}
