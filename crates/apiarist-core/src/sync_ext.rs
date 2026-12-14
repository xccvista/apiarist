//! 锁毒化（poisoning）策略的统一入口。
//!
//! # 为什么需要它
//!
//! `std::sync::Mutex::lock` / `RwLock::read` 返回 `LockResult`。持锁线程 panic 后，
//! 锁被标记为「毒化」，此后任何 `.lock().unwrap()` 都会在**所有其他线程**里
//! 二次 panic —— 一次局部失败被放大成进程级连环崩溃，而且真正的原因被
//! 「lock poisoned」这个二次错误掩盖掉。
//!
//! # 本项目的策略
//!
//! 取回毒化锁内部的数据继续使用。逐条理由：
//!
//! - **SQLite 连接**：写路径都在事务内，持锁线程 panic 时未提交事务已回滚，
//!   连接本身仍然有效；`state::Store` 是唯一的连接持有者，取回后照常读写即可。
//! - **短期内存集合**（正在执行/验证的任务集、挂起的审批、权限缓存、内核事件
//!   订阅者）：这些是「本进程此刻的运行时状态」，取回后按正常逻辑读写，
//!   比让整个进程 abort 更可维护；数据结构本身是 `HashSet`/`HashMap`/`Vec`，
//!   不存在只有部分写入的中间态。
//! - **原始错误不丢失**：panic 的现场信息（backtrace / 日志）在 panic 那一刻
//!   已经产生，不依赖锁的毒化标记来传递。
//!
//! 换句话说：毒化标记的价值是「提醒你可能读到了不一致的数据」，而本项目所有
//! 受锁保护的数据要么有事务保护、要么是没有不变量的容器 —— 该提醒的收益低于
//! 进程整体 abort 的代价。
//!
//! # 用法
//!
//! ```
//! use apiarist_core::sync_ext::{MutexExt, RwLockExt};
//! use std::sync::{Mutex, RwLock};
//!
//! let m = Mutex::new(7);
//! assert_eq!(*m.lock_recover(), 7);
//!
//! let rw = RwLock::new(vec![1, 2]);
//! assert_eq!(rw.read_recover().len(), 2);
//! {
//!     let mut w = rw.write_recover();
//!     w.push(3);
//! }
//! assert_eq!(rw.read_recover().len(), 3);
//! ```
//!
//! 在 `state::Store` 等实际调用处写法相同：`self.conn.lock_recover()`。
//!
//! 只在这两个 trait 里出现 `unwrap_or_else(|e| e.into_inner())`，
//! 其余代码一律通过方法名表达意图，便于全局审计与后续替换（例如换成
//! `parking_lot`，只需改本文件）。

use std::sync::{Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// `Mutex` 的「毒化不阻断」取锁。
pub trait MutexExt<T: ?Sized> {
    /// 取锁；若锁已被毒化，取回内部数据继续使用（见模块文档的策略说明）。
    fn lock_recover(&self) -> MutexGuard<'_, T>;
}

impl<T: ?Sized> MutexExt<T> for Mutex<T> {
    fn lock_recover(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// `RwLock` 的「毒化不阻断」取读写锁。
pub trait RwLockExt<T: ?Sized> {
    /// 取读锁；毒化时取回内部数据继续使用。
    fn read_recover(&self) -> RwLockReadGuard<'_, T>;
    /// 取写锁；毒化时取回内部数据继续使用。
    fn write_recover(&self) -> RwLockWriteGuard<'_, T>;
}

impl<T: ?Sized> RwLockExt<T> for RwLock<T> {
    fn read_recover(&self) -> RwLockReadGuard<'_, T> {
        self.read().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn write_recover(&self) -> RwLockWriteGuard<'_, T> {
        self.write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}
