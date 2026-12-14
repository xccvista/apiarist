//! 状态库测试：迁移备份命名解析与旧备份清理（backup_maintenance.rs）。
//! `backup_before_upgrade` 已经由升级链用例间接覆盖；此处补纯解析与清理规则。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    #[test]
    fn backup_name_parsing_accepts_valid_forms_and_rejects_malformed() {
        assert_eq!(
            parse_backup_name("apiarist-backup-v30-20261211T120000Z.db"),
            Some((30, "20261211T120000Z".to_string(), 0)),
            "无冲突后缀的标准名应解析为 seq=0"
        );
        assert_eq!(
            parse_backup_name("apiarist-backup-v30-20261211T120000Z-2.db"),
            Some((30, "20261211T120000Z".to_string(), 2)),
            "带冲突序号的名应解析出序号"
        );
        // 解析失败的文件一律不删：错误前缀 / 非数字版本 / 时间戳长度或后缀不符 / 空序号。
        assert_eq!(parse_backup_name("other.db"), None, "非备份前缀不解析");
        assert_eq!(
            parse_backup_name("apiarist-backup-vX-20261211T120000Z.db"),
            None,
            "版本号必须是纯数字"
        );
        assert_eq!(
            parse_backup_name("apiarist-backup-v30-20261211T12000.db"),
            None,
            "时间戳必须为 16 字符"
        );
        assert_eq!(
            parse_backup_name("apiarist-backup-v30-20261211T120000X.db"),
            None,
            "时间戳必须以 Z 结尾"
        );
        assert_eq!(
            parse_backup_name("apiarist-backup-v30-20261211T120000Z-.db"),
            None,
            "空序号非法"
        );
        assert_eq!(
            parse_backup_name("apiarist-backup--20261211T120000Z.db"),
            None,
            "空版本号非法"
        );
    }

    #[test]
    fn cleanup_keeps_newest_per_version_and_never_touches_unparsable() {
        let dir = temp_dir();
        for name in [
            "apiarist-backup-v30-20261201T000000Z.db", // v30 最旧 → 删
            "apiarist-backup-v30-20261202T000000Z.db", // v30 次旧 → 删
            "apiarist-backup-v30-20261203T000000Z.db", // v30 最新 → 留
            "apiarist-backup-v31-20261201T000000Z.db", // v31 仅一份 → 留
            "random-notes.db",                         // 不可解析 → 永不删
        ] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }

        let removed = cleanup_old_backups(&dir, 2);
        assert_eq!(removed, 1, "同一旧版本 3 份保留 2 份，只删最旧的 1 份");
        assert!(
            !dir.join("apiarist-backup-v30-20261201T000000Z.db").exists(),
            "最旧的一份应被删除"
        );
        assert!(
            dir.join("apiarist-backup-v30-20261202T000000Z.db").exists(),
            "保留额度内的较新一份不应被删"
        );
        assert!(
            dir.join("apiarist-backup-v30-20261203T000000Z.db").exists(),
            "同版本最新一份应保留"
        );
        assert!(
            dir.join("apiarist-backup-v31-20261201T000000Z.db").exists(),
            "不足 keep 份的版本应整体保留"
        );
        assert!(
            dir.join("random-notes.db").exists(),
            "解析失败的文件一律不删"
        );

        // keep=0：剩余可解析的全部删除（v30 两份 + v31 一份），不可解析的仍保留。
        assert_eq!(
            cleanup_old_backups(&dir, 0),
            3,
            "keep=0 时应删掉全部 3 份可解析备份"
        );
        assert!(!dir.join("apiarist-backup-v30-20261203T000000Z.db").exists());
        assert!(!dir.join("apiarist-backup-v31-20261201T000000Z.db").exists());
        assert!(dir.join("random-notes.db").exists());

        // 边界：keep 足够不删；目录不存在返回 0 不报错。
        assert_eq!(cleanup_old_backups(&dir, 5), 0, "keep 足够时不应删任何文件");
        assert_eq!(
            cleanup_old_backups(&dir.join("nonexistent"), 3),
            0,
            "不存在的目录应安全返回 0"
        );
    }

    #[test]
    fn cleanup_orders_same_stamp_by_conflict_sequence() {
        let dir = temp_dir();
        // 同一时间戳撞号产生的三份备份：seq=0（原始）、1、2。
        std::fs::write(dir.join("apiarist-backup-v30-20261211T120000Z.db"), b"x").unwrap();
        std::fs::write(dir.join("apiarist-backup-v30-20261211T120000Z-1.db"), b"x").unwrap();
        std::fs::write(dir.join("apiarist-backup-v30-20261211T120000Z-2.db"), b"x").unwrap();

        let removed = cleanup_old_backups(&dir, 1);
        assert_eq!(removed, 2, "保留最新 1 份，应删 2 份");
        assert!(
            !dir.join("apiarist-backup-v30-20261211T120000Z.db").exists(),
            "同时间戳按序号排序，seq=0 最先被删"
        );
        assert!(!dir
            .join("apiarist-backup-v30-20261211T120000Z-1.db")
            .exists());
        assert!(
            dir.join("apiarist-backup-v30-20261211T120000Z-2.db")
                .exists(),
            "序号最大者视为最新，应保留"
        );
    }
}
