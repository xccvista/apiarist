use super::*;
use rusqlite::Connection;
use std::path::PathBuf;

/// 写意图申请结果：批准返回行；冲突带持有者信息，供调用方拒绝并上报。
#[derive(Debug, Clone)]
pub enum WriteIntentClaim {
    Granted(WriteIntentRow),
    Conflict {
        intent_id: String,
        holder_session: String,
        lease_until: Option<i64>,
        /// 本次冲突已在 FIFO 队列中占位（1 = 下一个获准）。
        queue_position: i64,
        queued_intent_id: Option<String>,
    },
}

pub struct Store {
    pub(crate) conn: Mutex<Connection>,
    pub(crate) path: PathBuf,
}

impl Store {
    /// 取 SQLite 连接锁。
    ///
    /// 这是全库**唯一**的取连接方式：锁被毒化时取回内部连接继续用，而不是让
    /// 每个调用点各自 `unwrap()` 把一次局部 panic 放大成进程级崩溃
    /// （策略与理由见 [`crate::sync_ext`]）。
    ///
    /// 本方法刻意返回 `MutexGuard` 而非 `Result`：SQLite 连接本身没有「不可用」
    /// 状态（写路径都在事务内），真正的失败由具体的 SQL 调用返回 `rusqlite::Result`。
    pub(crate) fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        crate::sync_ext::MutexExt::lock_recover(&self.conn)
    }
}
