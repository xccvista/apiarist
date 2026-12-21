//! Store 内部辅助函数与行映射器。

#[cfg(unix)]
use crate::logging::LogErr;

use super::*;

/// 升级前一致性备份。WAL 模式下不能直接拷贝 `.db`，用 `VACUUM INTO` 生成
/// 独立快照；写入数据目录下的 `apiarist-backup-v<旧版本>-<时间戳>.db`。
pub(crate) fn backup_before_upgrade(
    conn: &Connection,
    db_path: &Path,
    old_version: i64,
) -> Result<()> {
    let dir = db_path.parent().unwrap_or_else(|| Path::new("."));
    let stamp = Utc::now().format("%Y%m%dT%H%M%SZ");
    let mut dest = dir.join(format!("apiarist-backup-v{old_version}-{stamp}.db"));
    let mut seq = 1;
    while dest.exists() {
        dest = dir.join(format!("apiarist-backup-v{old_version}-{stamp}-{seq}.db"));
        seq += 1;
    }
    let literal = dest.to_string_lossy().replace('\'', "''");
    conn.execute_batch(&format!("VACUUM INTO '{literal}'"))
        .with_context(|| format!("迁移前备份失败: {}", dest.display()))?;
    restrict_file_perms(&dest, 0o600);
    Ok(())
}
/// 备份文件命名：`apiarist-backup-v<旧版本>-<YYYYMMDDTHHMMSSZ>[-n].db`。
/// 解析失败返回 None（这类文件一律不删）。
pub(crate) fn parse_backup_name(name: &str) -> Option<(i64, String, u32)> {
    let rest = name.strip_prefix("apiarist-backup-v")?;
    let rest = rest.strip_suffix(".db")?;
    let (version, rest) = rest.split_once('-')?;
    if version.is_empty() || !version.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let version: i64 = version.parse().ok()?;
    let mut parts = rest.splitn(2, '-');
    let stamp = parts.next()?;
    // `%Y%m%dT%H%M%SZ` 固定 16 字符；畸形时间戳视为不可解析。
    if stamp.len() != 16 || !stamp.ends_with('Z') {
        return None;
    }
    let seq = match parts.next() {
        None => 0,
        Some(n) => {
            if n.is_empty() || !n.chars().all(|c| c.is_ascii_digit()) {
                return None;
            }
            n.parse().ok()?
        }
    };
    Some((version, stamp.to_string(), seq))
}
/// 清理迁移备份：同一旧版本只保留最近 `keep` 份（按时间戳 + 冲突序号排序），
/// 其余删除。解析失败的文件不删；返回实际删除数量。
pub(crate) fn cleanup_old_backups(dir: &Path, keep: usize) -> usize {
    let rd = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(_) => return 0,
    };
    let mut groups: std::collections::BTreeMap<i64, Vec<(String, u32, PathBuf)>> =
        std::collections::BTreeMap::new();
    for e in rd.filter_map(|e| e.ok()) {
        let name = e.file_name().to_string_lossy().to_string();
        if let Some((version, stamp, seq)) = parse_backup_name(&name) {
            groups
                .entry(version)
                .or_default()
                .push((stamp, seq, e.path()));
        }
    }
    let mut removed = 0;
    for mut items in groups.into_values() {
        if items.len() <= keep {
            continue;
        }
        items.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        let excess = items.len() - keep;
        for (_, _, path) in items.into_iter().take(excess) {
            if std::fs::remove_file(&path).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}
#[cfg(unix)]
pub(crate) fn restrict_file_perms(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    if let Ok(meta) = std::fs::metadata(path) {
        let mut p = meta.permissions();
        if p.mode() & 0o777 != mode {
            p.set_mode(mode);
            std::fs::set_permissions(path, p).ignore_with_log("备份权限收紧");
        }
    }
}
#[cfg(not(unix))]
pub(crate) fn restrict_file_perms(_path: &Path, _mode: u32) {}

/// 数据目录：仅当前用户可进入（ADR 0016 D2）。
#[cfg(unix)]
pub(crate) fn restrict_dir_perms(path: &Path) {
    restrict_file_perms(path, 0o700);
}
#[cfg(not(unix))]
pub(crate) fn restrict_dir_perms(_path: &Path) {}

/// 状态库及其 WAL / SHM 附属文件：仅当前用户可读写（不依赖 umask）。
pub(crate) fn restrict_db_perms(db_path: &Path) {
    restrict_file_perms(db_path, 0o600);
    for suffix in ["-wal", "-shm"] {
        let mut p = db_path.as_os_str().to_owned();
        p.push(suffix);
        restrict_file_perms(Path::new(&p), 0o600);
    }
}
/// 台账幂等落账：到达当前版本即视为 2/3/4/5 已应用，记录各自 SQL 的 checksum。
pub(crate) fn record_migrations(conn: &Connection) -> Result<()> {
    let now = Utc::now().to_rfc3339();
    for (version, sql) in [
        (2i64, MIGRATION_V2),
        (3, MIGRATION_V3),
        (4, MIGRATION_V4),
        (5, MIGRATION_V5),
        (6, MIGRATION_V6),
        (7, MIGRATION_V7),
        (8, MIGRATION_V8),
        (9, MIGRATION_V9),
        (10, MIGRATION_V10),
        (11, MIGRATION_V11),
        (12, MIGRATION_V12),
        (13, MIGRATION_V13),
        (14, MIGRATION_V14),
        (15, MIGRATION_V15),
        (16, MIGRATION_V16),
        (17, MIGRATION_V17),
        (18, MIGRATION_V18),
        (19, MIGRATION_V19),
        (20, MIGRATION_V20),
        (21, MIGRATION_V21),
        (22, MIGRATION_V22),
        (23, MIGRATION_V23),
        (24, MIGRATION_V24),
        (25, MIGRATION_V25),
        (26, MIGRATION_V26),
        (27, MIGRATION_V27),
        (28, MIGRATION_V28),
        (29, MIGRATION_V29),
        (30, MIGRATION_V30),
        (31, MIGRATION_V31),
        (32, MIGRATION_V32),
        (33, MIGRATION_V33),
        (34, knowledge_tree::MIGRATION_V34),
        (35, knowledge_publication::MIGRATION_V35),
        (36, knowledge_binding::MIGRATION_V36),
        (37, knowledge_binding::MIGRATION_V37),
        (38, knowledge_tree::MIGRATION_V38),
        (39, knowledge_publication::MIGRATION_V39),
        (40, requirement_sources::MIGRATION_V40),
        (41, knowledge_intake::MIGRATION_V41),
        (42, knowledge_intake::MIGRATION_V42),
        (43, project_roles::MIGRATION_V43),
        (44, requirements::MIGRATION_V44),
        (45, MIGRATION_V45),
    ] {
        conn.execute(
            "INSERT OR IGNORE INTO schema_migrations(version, applied_at, checksum)
             VALUES (?1, ?2, ?3)",
            params![version, now, sha256_hex(sql.as_bytes())],
        )?;
    }
    Ok(())
}
pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}
