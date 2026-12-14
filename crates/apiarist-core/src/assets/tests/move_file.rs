//! assets 测试：move_file 跨设备回退路径（复制 + 改名，不留双份）。

use super::super::*;
use std::path::Path;

#[test]
fn move_file_transfers_content_and_removes_source() {
    let root = std::env::temp_dir().join(format!("apiarist-move-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("src.bin");
    let dest = root.join("dst.bin");
    std::fs::write(&source, b"payload").unwrap();

    move_file(&source, &dest).unwrap();

    assert_eq!(std::fs::read(&dest).unwrap(), b"payload");
    assert!(!source.exists(), "移动后源文件应消失");
}

#[test]
fn move_file_failure_leaves_source_and_no_dest_artifacts() {
    // dest 的父目录不存在：rename 失败 → 回退复制也会失败 → 必须清理临时文件，
    // 且源文件保留（调用方据此重试或回滚）。
    let root = std::env::temp_dir().join(format!("apiarist-move-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&root).unwrap();
    let source = root.join("src.bin");
    let dest = root.join("no-such-dir").join("dst.bin");
    std::fs::write(&source, b"payload").unwrap();

    assert!(move_file(&source, &dest).is_err());

    assert!(source.exists(), "失败时源文件必须保留");
    assert!(
        !dest.with_extension("part").exists(),
        "失败时不得留下 .part 临时文件"
    );
    assert!(!Path::new(&dest).exists());
}
