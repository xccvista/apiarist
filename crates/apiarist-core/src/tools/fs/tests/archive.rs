//! fs 工具测试：覆盖前快照。

use super::super::*;
use super::common::*;

#[test]
fn archive_skips_missing_and_unchanged() {
    let root = temp_root();
    let trash = root.join("trash");
    let target = root.join("a.txt");

    assert!(archive_before_overwrite(&trash, "s1", &target, b"x")
        .unwrap()
        .is_none());

    std::fs::write(&target, "same").unwrap();
    assert!(archive_before_overwrite(&trash, "s1", &target, b"same")
        .unwrap()
        .is_none());

    let a = archive_before_overwrite(&trash, "s1", &target, b"new")
        .unwrap()
        .expect("内容不同应产生快照");
    assert_eq!(std::fs::read(&a.path).unwrap(), b"same");
    assert_eq!(a.old_hash, sha256_hex(b"same"));
    assert_eq!(a.new_hash, sha256_hex(b"new"));
    assert!(a.path.starts_with(trash.join("s1")));

    std::fs::remove_dir_all(&root).ok();
}
