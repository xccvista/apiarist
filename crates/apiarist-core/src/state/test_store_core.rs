//! 状态库测试：misc（第 1/2 片）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    #[test]
    fn fresh_db_creates_governance_tables() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);

        let conn = Connection::open(dir.join("apiarist.db")).unwrap();
        for t in [
            "schema_version",
            "schema_migrations",
            "sessions",
            "messages",
            "model_endpoints",
            "permission_grants",
            "write_intents",
            "trash_items",
            "audit_events",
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
            "kn_verdicts",
            "kn_provenance",
            "industry_packs",
            "pack_revisions",
            "pack_drafts",
            "inbox_items",
            "capabilities",
            "client_events",
            "client_cursors",
            "permission_requests",
            "session_overrides",
            "session_drafts",
            "mcp_pins",
        ] {
            assert!(table_exists(&conn, t), "缺少表 {t}");
        }
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            n,
            SCHEMA_VERSION - 1,
            "应登记 v2~v{SCHEMA_VERSION} 的迁移台账"
        );
        let v8_checksum: String = conn
            .query_row(
                "SELECT checksum FROM schema_migrations WHERE version = 8",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v8_checksum, sha256_hex(MIGRATION_V8.as_bytes()));
        let v10_checksum: String = conn
            .query_row(
                "SELECT checksum FROM schema_migrations WHERE version = 10",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v10_checksum, sha256_hex(MIGRATION_V10.as_bytes()));
        let v11_checksum: String = conn
            .query_row(
                "SELECT checksum FROM schema_migrations WHERE version = 11",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v11_checksum, sha256_hex(MIGRATION_V11.as_bytes()));
        let v12_checksum: String = conn
            .query_row(
                "SELECT checksum FROM schema_migrations WHERE version = 12",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v12_checksum, sha256_hex(MIGRATION_V12.as_bytes()));
        let v13_checksum: String = conn
            .query_row(
                "SELECT checksum FROM schema_migrations WHERE version = 13",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v13_checksum, sha256_hex(MIGRATION_V13.as_bytes()));
        let v14_checksum: String = conn
            .query_row(
                "SELECT checksum FROM schema_migrations WHERE version = 14",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v14_checksum, sha256_hex(MIGRATION_V14.as_bytes()));
        let v15_checksum: String = conn
            .query_row(
                "SELECT checksum FROM schema_migrations WHERE version = 15",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v15_checksum, sha256_hex(MIGRATION_V15.as_bytes()));
        let v29_checksum: String = conn
            .query_row(
                "SELECT checksum FROM schema_migrations WHERE version = 29",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(v29_checksum, sha256_hex(MIGRATION_V29.as_bytes()));
        let has_asset_id: bool = conn
            .prepare("PRAGMA table_info(trash_items)")
            .unwrap()
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .filter_map(|c| c.ok())
            .any(|c| c == "asset_id");
        assert!(has_asset_id, "trash_items 应增加 asset_id 列");
        for (table, column) in [
            ("projects", "industry"),
            ("projects", "industry_rev"),
            ("sessions", "industry_rev"),
        ] {
            assert!(
                has_column(&conn, table, column).unwrap(),
                "{table} 应增加 {column} 列"
            );
        }
    }

    #[test]
    fn settings_roundtrip_and_defaults_absent() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        assert!(store.settings_get("audit.warn_bytes").unwrap().is_none());
        store
            .settings_set("audit.warn_bytes", &serde_json::json!(268435456))
            .unwrap();
        store
            .settings_set("audit.warn_bytes", &serde_json::json!(1024))
            .unwrap();
        assert_eq!(
            store.settings_get("audit.warn_bytes").unwrap(),
            Some(serde_json::json!(1024))
        );
        store
            .settings_set("backup.keep", &serde_json::json!({"n": 2}))
            .unwrap();
        assert_eq!(
            store.settings_get("backup.keep").unwrap(),
            Some(serde_json::json!({"n": 2}))
        );
    }

    #[test]
    fn upgrade_from_v3_backs_up_and_keeps_rows() {
        let dir = temp_dir();
        let db = dir.join("apiarist.db");

        // 造一个 v3 旧库（无治理表）。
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
            conn.execute(
                "INSERT OR REPLACE INTO schema_version(version, applied_at) VALUES (3, 'x')",
                [],
            )
            .unwrap();
            conn.execute(
                "INSERT INTO sessions(id, name, created_at, updated_at, status) VALUES ('s1', '旧会话', 'x', 'x', 'active')",
                [],
            )
            .unwrap();
        }

        let store = Store::open(&db).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);

        // 备份存在且可独立打开、旧会话还在。
        let backups: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| {
                e.file_name()
                    .to_string_lossy()
                    .starts_with("apiarist-backup-v3-")
            })
            .collect();
        assert_eq!(backups.len(), 1, "升级前应生成一份 v3 备份");
        let old = Connection::open(backups[0].path()).unwrap();
        assert_eq!(
            old.query_row("SELECT MAX(version) FROM schema_version", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            3
        );
        assert_eq!(
            old.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert!(!table_exists(&old, "permission_grants"), "备份应保留旧结构");

        // 新库有治理表与台账。
        let conn = Connection::open(&db).unwrap();
        assert!(table_exists(&conn, "permission_grants"));
        assert!(table_exists(&conn, "trash_items"));
        assert!(table_exists(&conn, "settings"));
        assert!(table_exists(&conn, "projects"));
        assert!(table_exists(&conn, "assets"));
        assert!(table_exists(&conn, "kn_snapshots"));
        assert!(table_exists(&conn, "industry_packs"));
        assert!(table_exists(&conn, "inbox_items"));
        assert!(table_exists(&conn, "capabilities"));
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, SCHEMA_VERSION - 1);
    }
}
