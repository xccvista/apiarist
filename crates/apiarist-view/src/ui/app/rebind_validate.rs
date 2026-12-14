//! 改绑工作目录的视图侧预校验。
//!
//! 与内核 `assign_working_dir`（`endpoint/session.rs`）同口径：绝对路径、已存在、
//! 不与其他会话目录互相包含、不碰内核数据目录。这里只做**提前拦截与字段级提示**，
//! 真正的硬边界仍由内核在落库前复核；视图放行不等于内核放行。

use apiarist_core::permission::covers_path;
use std::path::{Path, PathBuf};

/// 去掉 Windows `\\?\` / `\\?\UNC\` 前缀，与内核 `tools::canonical` 对齐。
fn strip_verbatim(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{rest}"))
    } else if let Some(rest) = text.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path
    }
}

/// 已存在路径的规范形式；不存在时退回原路径（调用方已先校验存在性）。
fn canonical_or_raw(path: &Path) -> PathBuf {
    std::fs::canonicalize(path)
        .map(strip_verbatim)
        .unwrap_or_else(|_| strip_verbatim(path.to_path_buf()))
}

/// 校验新工作目录。返回面向用户的中文错误，供输入框下方直接展示。
pub(crate) fn validate_work_dir(
    dir: &str,
    other_dirs: &[PathBuf],
    data_dir: &Path,
) -> Result<(), String> {
    let raw = PathBuf::from(dir.trim());
    if raw.as_os_str().is_empty() {
        return Err("请填写绝对路径".to_string());
    }
    if !raw.is_absolute() {
        return Err(format!("工作目录必须是绝对路径：{}", raw.display()));
    }
    if !raw.is_dir() {
        return Err(format!("工作目录不存在或不是目录：{}", raw.display()));
    }

    let path = canonical_or_raw(&raw);
    for other in other_dirs {
        let Ok(existing) = std::fs::canonicalize(other) else {
            // 其他会话目录已失效：内核会再查一次，这里不拿陈旧路径误拦。
            continue;
        };
        let other = strip_verbatim(existing);
        if covers_path(&path, &other) || covers_path(&other, &path) {
            return Err(format!(
                "工作目录与会话目录重叠（ADR 0004 D2 硬边界）：{}",
                other.display()
            ));
        }
    }

    let root = canonical_or_raw(data_dir);
    if covers_path(&path, &root) || covers_path(&root, &path) {
        return Err("禁止把内核数据目录（或其上级）绑定为会话工作目录".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::validate_work_dir;
    use std::path::PathBuf;

    struct Fixture {
        root: PathBuf,
    }

    impl Fixture {
        fn new(name: &str) -> Self {
            let root =
                std::env::temp_dir().join(format!("apiarist-rebind-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("data")).unwrap();
            std::fs::create_dir_all(root.join("sessions/one")).unwrap();
            std::fs::create_dir_all(root.join("sessions/two")).unwrap();
            std::fs::create_dir_all(root.join("outside")).unwrap();
            Self { root }
        }

        fn path(&self, rel: &str) -> PathBuf {
            self.root.join(rel)
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn rejects_empty_relative_and_missing_paths() {
        let fx = Fixture::new("basic");
        let err = validate_work_dir("  ", &[], &fx.path("data")).unwrap_err();
        assert!(err.contains("绝对路径"), "{err}");

        let err = validate_work_dir("relative/dir", &[], &fx.path("data")).unwrap_err();
        assert!(err.contains("必须是绝对路径"), "{err}");

        let err = validate_work_dir(
            fx.path("not-exists").to_string_lossy().as_ref(),
            &[],
            &fx.path("data"),
        )
        .unwrap_err();
        assert!(err.contains("不存在或不是目录"), "{err}");
    }

    #[test]
    fn rejects_overlapping_session_dirs_in_both_directions() {
        let fx = Fixture::new("overlap");
        let one = fx.path("sessions/one");
        let err = validate_work_dir(
            fx.path("sessions").to_string_lossy().as_ref(),
            std::slice::from_ref(&one),
            &fx.path("data"),
        )
        .unwrap_err();
        assert!(err.contains("重叠"), "{err}");

        let err = validate_work_dir(
            one.to_string_lossy().as_ref(),
            &[fx.path("sessions")],
            &fx.path("data"),
        )
        .unwrap_err();
        assert!(err.contains("重叠"), "{err}");
    }

    #[test]
    fn rejects_kernel_data_dir_and_its_ancestor() {
        let fx = Fixture::new("data-dir");
        let err = validate_work_dir(
            fx.path("data").to_string_lossy().as_ref(),
            &[],
            &fx.path("data"),
        )
        .unwrap_err();
        assert!(err.contains("内核数据目录"), "{err}");

        let err = validate_work_dir(
            fx.path("").to_string_lossy().as_ref(),
            &[],
            &fx.path("data"),
        )
        .unwrap_err();
        assert!(err.contains("内核数据目录"), "{err}");
    }

    #[test]
    fn accepts_unrelated_existing_dir() {
        let fx = Fixture::new("ok");
        validate_work_dir(
            fx.path("outside").to_string_lossy().as_ref(),
            &[fx.path("sessions/one"), fx.path("sessions/two")],
            &fx.path("data"),
        )
        .unwrap();
    }
}
