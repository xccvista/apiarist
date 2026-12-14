//! assets：保留期常量。

/// 回收窗口默认天数（需求 §7.8；设置可调 1–30）。
pub const TRASH_WINDOW_DEFAULT_DAYS: i64 = 7;

/// 墓碑到物理清除的最短保留期（数值属 `OPEN`，这里只作为执行下限）。
pub const TOMBSTONE_RETENTION_DAYS: i64 = 30;

pub(crate) const DAY_MS: i64 = 86_400_000;

pub(crate) const MAX_INLINE_EDIT_BYTES: usize = 2 * 1024 * 1024;
