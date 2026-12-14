//! 测试公共设施（仅 `cfg(test)` 编译）：跨模块共享的夹具基座。
//!
//! 当前提供 [`TempDir`]：临时目录 RAII 守卫，Drop 时自动清理，断言 panic
//! 也不泄漏 `/tmp` 下的测试目录（rust-test-authoring-spec §5.2）。
//! 各模块的 `setup()` 夹具应返回本守卫而非裸 `PathBuf`，用例尾部不再手写
//! `remove_dir_all`。

#![cfg(test)]

/// 临时目录守卫：Drop 时自动清理。
///
/// Deref 到 `Path`，因此 `dir.join(..)`、把 `&dir` 传给 `&Path` 等既有写法不变；
/// 同时实现 `AsRef<Path>`。
pub(crate) struct TempDir(std::path::PathBuf);

impl std::ops::Deref for TempDir {
    type Target = std::path::Path;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AsRef<std::path::Path> for TempDir {
    fn as_ref(&self) -> &std::path::Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// 建一个唯一命名的临时目录并返回守卫（uuid 后缀避免并发用例互踩）。
pub(crate) fn temp_dir(prefix: &str) -> TempDir {
    let d = std::env::temp_dir().join(format!("apiarist-{prefix}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&d).unwrap();
    TempDir(d)
}
