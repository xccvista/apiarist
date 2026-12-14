//! 状态库测试：misc（第 2/2 片）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    #[test]
    fn upgrade_from_v4_backs_up_and_keeps_old_structure() {
        let dir = temp_dir();
        let db = dir.join("apiarist.db");

        // 造一个 v4 旧库（有治理表，无 v5 表）。
        {
            let conn = Connection::open(&db).unwrap();
            conn.execute_batch(BASE_SCHEMA).unwrap();
            conn.execute_batch("ALTER TABLE messages ADD COLUMN reasoning TEXT;")
                .unwrap();
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN working_dir TEXT;
                 ALTER TABLE messages ADD COLUMN tool_json TEXT;",
            )
            .unwrap();
            conn.execute_batch(MIGRATION_V4).unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO schema_version(version, applied_at) VALUES (4, 'x')",
                [],
            )
            .unwrap();
        }

        let store = Store::open(&db).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);

        let backups: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("apiarist-backup-v4-")
            })
            .collect();
        assert_eq!(backups.len(), 1, "升级前应生成一份 v4 备份");
        let old = Connection::open(backups[0].path()).unwrap();
        assert_eq!(
            old.query_row("SELECT MAX(version) FROM schema_version", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            4
        );
        assert!(table_exists(&old, "audit_events"), "备份应保留 v4 结构");
        assert!(!table_exists(&old, "settings"), "备份不应含 v5 表");
        assert!(!table_exists(&old, "requirement_links"));
        assert!(!table_exists(&old, "projects"), "备份不应含 v6 表");
        assert!(!table_exists(&old, "scopes"), "备份不应含 v7 表");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(backups[0].path())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "备份文件应为 0600");
        }
        drop(old);

        let conn = Connection::open(&db).unwrap();
        for t in [
            "settings",
            "specs",
            "spec_revisions",
            "spec_requirements",
            "requirement_links",
            "projects",
            "scopes",
            "tasks",
            "task_events",
            "schedules",
            "outbox",
            "assets",
            "asset_refs",
            "asset_events",
            "kn_sources",
            "kn_snapshots",
            "kn_snapshot_docs",
            "kn_cards",
            "industry_packs",
            "pack_revisions",
            "pack_drafts",
            "inbox_items",
            "capabilities",
        ] {
            assert!(table_exists(&conn, t), "升级后缺少表 {t}");
        }
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, SCHEMA_VERSION - 1);
        drop(conn);
        drop(store);
    }
}
