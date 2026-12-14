//! 本机路径约定。V0 只用三个位置：状态库、端点信息、日志。

#[cfg(unix)]
use crate::logging::LogErr;

use std::path::{Path, PathBuf};

/// 便携标记文件名（ADR 0023 D2）：可执行文件同目录存在该文件即进入
/// 「便携模式」——数据根变为 `<exe 目录>/data`，配置候选限释放目录内
/// （见 [`crate::config::config_candidates`]）。
pub const PORTABLE_MARKER: &str = "APIARIST_PORTABLE";

/// 便携数据根目录名（释放目录下的子目录，ADR 0023 D3）。
const PORTABLE_DATA_SUBDIR: &str = "data";

/// 便携模式判定（纯函数，便于单测）：exe 目录存在 `APIARIST_PORTABLE`
/// **文件**即生效；同名目录不算（`is_file` 口径）。
pub(crate) fn portable_root_from(exe_dir: &Path) -> Option<PathBuf> {
    exe_dir
        .join(PORTABLE_MARKER)
        .is_file()
        .then(|| exe_dir.to_path_buf())
}

/// 便携模式下返回释放目录（可执行文件所在目录），否则 None。
/// `current_exe()` 取不到时按非便携处理，落回平台默认目录。
pub fn portable_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    portable_root_from(exe.parent()?)
}

/// 便携数据根：`<释放目录>/data`（纯函数，`data_dir` 与配置候选共用）。
pub(crate) fn portable_data_root(release_dir: &Path) -> PathBuf {
    release_dir.join(PORTABLE_DATA_SUBDIR)
}

/// 数据根目录。解析顺序（ADR 0023 D2）：
/// 1. `APIARIST_DATA_DIR` 覆盖（测试 / 逃生通道，最高优先）；
/// 2. 便携标记：exe 同目录有 `APIARIST_PORTABLE` → `<exe 目录>/data`；
/// 3. 平台默认：`%LOCALAPPDATA%\apiarist` → `~/.apiarist` → `.apiarist`。
pub fn data_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("APIARIST_DATA_DIR") {
        return PathBuf::from(dir);
    }
    if let Some(root) = portable_root() {
        return portable_data_root(&root);
    }
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        return PathBuf::from(local).join("apiarist");
    }
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join(".apiarist");
    }
    PathBuf::from(".apiarist")
}

pub fn db_path() -> PathBuf {
    data_dir().join("apiarist.db")
}

/// 内核运行信息（端口 + 握手 token）。仅当前用户可读。
pub fn endpoint_path() -> PathBuf {
    data_dir().join("endpoint.json")
}

/// 内核 PID 记录：用于强杀残留检测与启动回收（NFR-04）。
pub fn kernel_pid_path() -> PathBuf {
    data_dir().join("kernel.pid")
}

pub fn log_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn ensure_data_dir() -> std::io::Result<()> {
    let dir = data_dir();
    create_dir_all_with_path(&dir)?;
    restrict_dir(&dir);
    let log = log_dir();
    create_dir_all_with_path(&log)?;
    restrict_dir(&log);
    Ok(())
}

/// 带路径上下文的 `create_dir_all`：释放目录只读（便携模式常见于 Program Files /
/// 只读 U 盘）时必须显式失败（ADR 0023 D4），绝不静默回落平台默认目录；
/// 标准 io 错误不带路径，这里补上。
fn create_dir_all_with_path(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir).map_err(|e| {
        std::io::Error::new(e.kind(), format!("无法创建数据目录 {}: {e}", dir.display()))
    })
}

/// 数据目录只允许当前用户进入（ADR 0016 D2），不依赖 umask。
/// `pub(crate)`：工具输出归档目录（`tools::archive`）落盘后同样要收紧。
#[cfg(unix)]
pub(crate) fn restrict_dir(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
        .ignore_with_log("目录权限收紧");
}

#[cfg(not(unix))]
pub(crate) fn restrict_dir(_path: &std::path::Path) {}

/// 运行信息等凭据文件只允许当前用户读写（NFR-15）。
///
/// `endpoint.json` 含握手 token，不依赖父目录权限或 umask；写入后立即收紧到 `0600`。
#[cfg(unix)]
pub fn restrict_file(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
        .ignore_with_log("文件权限收紧");
}

#[cfg(not(unix))]
pub fn restrict_file(_path: &std::path::Path) {}

#[cfg(test)]
mod tests {
    use super::*;

    /// 便携标记只认「exe 同目录的文件」：有标记 → 释放目录生效；
    /// 无标记 / 标记是同名目录（误放）→ 不生效（ADR 0023 D2，is_file 口径）。
    #[test]
    fn portable_marker_only_accepts_a_file_next_to_the_exe() {
        let root = crate::testkit::temp_dir("portable-marker");

        // Arrange: 无标记
        assert_eq!(portable_root_from(&root), None, "无标记不应进入便携模式");

        // Act + Assert: 目录形态的同名条目不算标记
        std::fs::create_dir(root.join(PORTABLE_MARKER)).unwrap();
        assert_eq!(
            portable_root_from(&root),
            None,
            "同名目录不是标记（is_file 口径）"
        );

        // Act + Assert: 空文件标记生效，返回 exe 所在目录
        std::fs::remove_dir(root.join(PORTABLE_MARKER)).unwrap();
        std::fs::write(root.join(PORTABLE_MARKER), "").unwrap();
        assert_eq!(
            portable_root_from(&root),
            Some(root.to_path_buf()),
            "空文件标记应生效并返回释放目录"
        );
    }

    /// 便携数据根固定在 `<释放目录>/data`（ADR 0023 D3）。
    #[test]
    fn portable_data_root_is_the_data_subdir_of_the_release_dir() {
        let root = crate::testkit::temp_dir("portable-data-root");

        let got = portable_data_root(&root);

        assert_eq!(got, root.join("data"));
    }

    /// 数据目录创建失败必须带失败路径（ADR 0023 D4：只读释放目录显式报错，
    /// 不静默回落）。unix 下补只读目录形态；「父路径是文件」形态跨平台必失败。
    #[test]
    fn create_dir_all_with_path_reports_the_offending_path_on_failure() {
        let root = crate::testkit::temp_dir("readonly-data");

        // 形态一：父路径是文件 → 任何平台都失败。
        let as_file = root.join("not-a-dir");
        std::fs::write(&as_file, "x").unwrap();
        let err = create_dir_all_with_path(&as_file.join("sub")).expect_err("应失败");
        let msg = err.to_string();
        assert!(
            msg.contains(&as_file.join("sub").display().to_string()),
            "错误信息应带失败路径，便于定位只读释放目录：{msg}"
        );

        // 形态二：只读父目录（仅 unix；root 用户不受权限位约束，实测会成功 → 跳过）。
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let ro = root.join("ro");
            std::fs::create_dir(&ro).unwrap();
            std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o500)).unwrap();
            let err = create_dir_all_with_path(&ro.join("data"));
            std::fs::set_permissions(&ro, std::fs::Permissions::from_mode(0o700)).unwrap();
            match err {
                Err(e) => {
                    let msg = e.to_string();
                    assert!(
                        msg.contains(&ro.display().to_string()),
                        "错误应带路径：{msg}"
                    );
                }
                Ok(()) => eprintln!("跳过只读形态：以 root 运行，权限位不约束"),
            }
        }
    }
}

#[cfg(all(test, unix))]
mod permission_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn restrict_file_tightens_existing_mode() {
        let root = crate::testkit::temp_dir("paths-test");
        let file = root.join("endpoint.json");
        std::fs::write(&file, "{}").unwrap();
        // 先放宽，确认会被显式收紧，而不是依赖 umask。
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o644)).unwrap();
        restrict_file(&file);
        assert_eq!(
            std::fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}
