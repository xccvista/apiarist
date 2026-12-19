//! 同键互斥：用操作系统文件锁保证同一 `(caller, project, requestId)` 同一时刻只有一个持有者。
//!
//! 第四轮复核指出「检查过期 → 删除 → 重建」的租约占位不是原子比较交换：两个恢复者可同时
//! 判定过期并互相删掉对方刚建的占位，且无持有者身份的 `release` 会迟到误删新持有者。
//! 现改为直接对 `<sha256(key)>.lock` 取操作系统独占锁（`File::try_lock`）：
//! - 持有者进程存活期间锁一直有效（提交/恢复全过程不释放），慢 RPC 期间恢复者抢不到锁；
//! - 持有者进程崩溃时由操作系统自动释放，不存在「租约过期」窗口；
//! - 锁只在关闭句柄时释放，无需 `release`，不会误删他人占位；
//! - 锁文件本身不删除：删除会让新旧进程拿到不同对象而失去互斥。

use std::fs::{File, OpenOptions};
use std::path::{Path, PathBuf};

/// 持有期间独占该请求键；Drop（关闭句柄）即释放。
pub(super) struct ClaimGuard {
    _file: File,
}

pub(super) fn lock_path(dir: &Path, key: &str) -> PathBuf {
    let digest = crate::state::sha256_hex(key.as_bytes());
    dir.join(format!("{digest}.lock"))
}

/// 尝试取得该请求键的独占锁；被其他存活持有者占用时返回 `None`。
pub(super) fn try_claim(dir: &Path, key: &str) -> Option<ClaimGuard> {
    claim_in(dir, key)
}

/// 项目级准入锁：放在本机用户临时目录，协调日志目录不同的服务实例（同一 OS 用户/本机）。
/// 项目 id 全局唯一，锁文件按 key 摘要命名，不删除。
pub(super) fn try_claim_global(key: &str) -> Option<ClaimGuard> {
    let dir = std::env::temp_dir().join("apiarist-agent-service-locks");
    std::fs::create_dir_all(&dir).ok()?;
    crate::paths::restrict_dir(&dir);
    claim_in(&dir, key)
}

fn claim_in(dir: &Path, key: &str) -> Option<ClaimGuard> {
    let path = lock_path(dir, key);
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .ok()?;
    file.try_lock()
        .is_ok()
        .then_some(ClaimGuard { _file: file })
}
