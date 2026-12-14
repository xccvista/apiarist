//! atomic_write 单元测试：新建、覆写、temp 清理、失败路径。

use super::super::atomic::atomic_write;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// 唯一命名夹具：temp_dir 下纳秒时间戳 + pid 命名的子目录。
fn unique_dir() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("apiarist-atomic-test-{nanos}-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("创建测试夹具目录失败");
    dir
}

#[test]
fn new_file_content_matches_byte_for_byte() {
    let dir = unique_dir();
    let target = dir.join("new.txt");
    let content = b"hello \xe4\xb8\xad\xe6\x96\x87\n";
    atomic_write(&target, content).expect("atomic_write 应成功");
    assert_eq!(fs::read(&target).expect("读取目标文件失败"), content);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn overwrite_replaces_old_content_fully() {
    let dir = unique_dir();
    let target = dir.join("old.txt");
    fs::write(&target, b"old content that is much longer than new").expect("写入旧内容失败");
    atomic_write(&target, b"new").expect("atomic_write 应成功");
    assert_eq!(fs::read(&target).expect("读取目标文件失败"), b"new");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn no_temp_leftovers_after_write() {
    let dir = unique_dir();
    let target = dir.join("clean.txt");
    atomic_write(&target, b"x").expect("atomic_write 应成功");
    let leftovers: Vec<String> = fs::read_dir(&dir)
        .expect("读取目录失败")
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(leftovers.is_empty(), "存在 temp 残留：{leftovers:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_parent_dir_returns_err_with_message() {
    let dir = unique_dir();
    let target = dir.join("no-such-dir").join("x.txt");
    let err = atomic_write(&target, b"x").expect_err("父目录不存在应返回 Err");
    assert!(
        err.to_string().contains("失败"),
        "错误文案应含「失败」，实际：{err}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn empty_content_writes_empty_file() {
    let dir = unique_dir();
    let target = dir.join("empty.txt");
    atomic_write(&target, b"").expect("atomic_write 应成功");
    assert_eq!(fs::read(&target).expect("读取目标文件失败"), b"");
    let _ = fs::remove_dir_all(&dir);
}
