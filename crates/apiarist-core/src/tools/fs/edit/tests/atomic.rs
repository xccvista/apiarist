//! atomic_write 单元测试：新建、覆写、temp 清理、失败路径。

use super::super::atomic::atomic_write;
use crate::testkit::temp_dir;
use std::fs;

#[test]
fn new_file_content_matches_byte_for_byte() {
    let dir = temp_dir("atomic");
    let target = dir.join("new.txt");
    let content = b"hello \xe4\xb8\xad\xe6\x96\x87\n";
    atomic_write(&target, content).expect("atomic_write 应成功");
    assert_eq!(fs::read(&target).expect("读取目标文件失败"), content);
}

#[test]
fn overwrite_replaces_old_content_fully() {
    let dir = temp_dir("atomic");
    let target = dir.join("old.txt");
    fs::write(&target, b"old content that is much longer than new").expect("写入旧内容失败");
    atomic_write(&target, b"new").expect("atomic_write 应成功");
    assert_eq!(fs::read(&target).expect("读取目标文件失败"), b"new");
}

#[test]
fn no_temp_leftovers_after_write() {
    let dir = temp_dir("atomic");
    let target = dir.join("clean.txt");
    atomic_write(&target, b"x").expect("atomic_write 应成功");
    let leftovers: Vec<String> = fs::read_dir(&dir)
        .expect("读取目录失败")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(leftovers.is_empty(), "存在 temp 残留：{leftovers:?}");
}

#[test]
fn missing_parent_dir_returns_err_with_message() {
    let dir = temp_dir("atomic");
    let target = dir.join("no-such-dir").join("x.txt");
    let err = atomic_write(&target, b"x").expect_err("父目录不存在应返回 Err");
    assert!(
        err.to_string().contains("失败"),
        "错误文案应含「失败」，实际：{err}"
    );
}

#[test]
fn empty_content_writes_empty_file() {
    let dir = temp_dir("atomic");
    let target = dir.join("empty.txt");
    atomic_write(&target, b"").expect("atomic_write 应成功");
    assert_eq!(fs::read(&target).expect("读取目标文件失败"), b"");
}

#[cfg(windows)]
#[test]
fn locked_destination_keeps_old_bytes_and_leaves_no_temporary_file() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = temp_dir("atomic-lock");
    let target = dir.join("中文 笔记.txt");
    fs::write(&target, b"original").unwrap();
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(&target)
        .unwrap();

    let error = atomic_write(&target, b"new").expect_err("独占文件不允许替换");
    drop(lock);

    assert!(error.to_string().contains("覆写"), "{error:#}");
    assert_eq!(fs::read(&target).unwrap(), b"original");
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
}
