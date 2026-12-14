//! Store 的构建、数据目录与测试辅助。

use super::*;
use anyhow::{Context, Result};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

impl Store {
    /// 打开（或创建）状态库。
    ///
    /// 顺序有意义：先建目录并收紧目录权限 → 打开连接 → 设 WAL / 外键 / busy_timeout
    /// → 迁移（失败直接返回，不触碰既有备份，ADR 0016 D3）→ 再收紧一次文件权限
    /// （迁移可能新建 WAL/SHM 文件）→ 清理超过 2 份的旧备份。
    ///
    /// # Errors
    ///
    /// 以下任一情况返回错误，均已带上下文：
    /// - 数据目录创建失败（权限 / 磁盘不可写）；
    /// - SQLite 无法打开或创建库文件；
    /// - schema 迁移失败——此时**不触碰**既有备份，库文件保持迁移前状态（ADR 0016 D3）。
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("创建数据目录失败: {}", parent.display()))?;
            restrict_dir_perms(parent);
        }
        let conn = Connection::open(path)
            .with_context(|| format!("打开状态库失败: {}", path.display()))?;
        conn.pragma_update(None, "journal_mode", "WAL").ok();
        conn.pragma_update(None, "foreign_keys", "ON").ok();
        conn.busy_timeout(std::time::Duration::from_secs(5)).ok();
        restrict_db_perms(path);
        let store = Store {
            conn: Mutex::new(conn),
            path: path.to_path_buf(),
        };
        // 迁移失败时直接返回，不触碰既有备份（ADR 0016 D3）。
        store.init_schema()?;
        restrict_db_perms(path);
        if let Some(dir) = path.parent() {
            cleanup_old_backups(dir, 2);
        }
        Ok(store)
    }

    /// 测试用：状态库路径（打开第二条连接模拟时间流逝 / 并发写入）。
    #[cfg(test)]
    pub fn path_for_test(&self) -> PathBuf {
        self.path.clone()
    }

    /// 数据目录（状态库所在目录）；回收区与归档文件都在其下。
    pub fn data_dir(&self) -> PathBuf {
        self.path
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| PathBuf::from("."))
    }
}
