//! 原子写 helper（设计文档 §5.5 第 3 条）：同目录 temp 写入 → 文件 sync_all →
//! rename 覆写目标 → Unix 上尽力同步父目录。任何一步失败都尽力清理 temp 并返回显式
//! 错误，目标文件保持原状。供后续 tool.rs 接入，本卡自包含。

use crate::logging::LogErr;
use anyhow::{Context, Result};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// 原子写（设计文档 §5.5 第 3 条）：同目录 temp 文件写入 → sync_all → rename 覆写目标 → Unix 上尽力同步父目录。
/// 任何一步失败：尽力清理 temp（ignore_with_log），返回显式错误，目标文件保持原状。
pub fn atomic_write(path: &Path, content: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(Path::new)
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_string());
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp = parent.join(format!("{file_name}.tmp-{nanos}-{}", std::process::id()));

    // Windows 刷盘要求写权限；只读重开再 sync_all 会报拒绝访问。
    // 独占创建，失败时不可误删别人已创建的同名文件。
    let mut file = fs::File::create_new(&temp)
        .with_context(|| format!("创建临时文件 {} 失败", temp.display()))?;
    let saved = file
        .write_all(content)
        .with_context(|| format!("写入临时文件 {} 失败", temp.display()))
        .and_then(|()| {
            file.sync_all()
                .with_context(|| format!("临时文件刷盘失败：{}", temp.display()))
        });
    drop(file);
    saved.inspect_err(|_| fs::remove_file(&temp).ignore_with_log("清理临时文件"))?;

    fs::rename(&temp, path)
        .with_context(|| format!("覆写 {} 失败", path.display()))
        .inspect_err(|_e| {
            fs::remove_file(&temp).ignore_with_log("清理临时文件");
        })?;

    // 目录 fsync 失败可容忍：数据已在文件里，目录项持久化失败只影响崩溃后可见性。
    #[cfg(unix)]
    fs::File::open(parent)
        .and_then(|f| f.sync_all())
        .ignore_with_log("目录 fsync 失败（数据已落盘，仅影响崩溃后可见性）");

    Ok(())
}
