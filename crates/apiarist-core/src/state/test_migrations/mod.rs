//! 状态库测试：migrations（按职责拆两片：逐版本断言 + 升级路径）。

#![cfg(test)]

mod knowledge_origins;
mod upgrade_paths;

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    #[test]
    fn cleanup_keeps_two_latest_backups_per_version() {
        let dir = temp_dir();
        let names = [
            "apiarist-backup-v4-20260101T000000Z.db",
            "apiarist-backup-v4-20260102T000000Z.db",
            "apiarist-backup-v4-20260103T000000Z-1.db",
            "apiarist-backup-v4-20260103T000000Z-2.db",
            "apiarist-backup-v4-garbage.db",
            "apiarist-backup-v4-notatimestamp.db",
        ];
        for n in names {
            std::fs::write(dir.join(n), b"x").unwrap();
        }

        let removed = cleanup_old_backups(&dir, 2);
        assert_eq!(removed, 2);

        let left: Vec<String> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .collect();
        assert!(left.contains(&"apiarist-backup-v4-20260103T000000Z-1.db".to_string()));
        assert!(left.contains(&"apiarist-backup-v4-20260103T000000Z-2.db".to_string()));
        assert!(!left.contains(&"apiarist-backup-v4-20260101T000000Z.db".to_string()));
        assert!(!left.contains(&"apiarist-backup-v4-20260102T000000Z.db".to_string()));
        // 解析失败的不删。
        assert!(left.contains(&"apiarist-backup-v4-garbage.db".to_string()));
        assert!(left.contains(&"apiarist-backup-v4-notatimestamp.db".to_string()));
    }

    /// v20：`messages` 增加 `dedup_key` 幂等键 + 部分唯一索引（approval 卡
    /// 「同一 requestId 终态走 UPDATE 不追加新行」的地基）。
    #[test]
    fn store_v20_adds_message_dedup_key_and_partial_index() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        {
            let conn = store.conn();
            let cols: Vec<String> = conn
                .prepare("PRAGMA table_info(messages)")
                .unwrap()
                .query_map([], |r| r.get::<_, String>(1))
                .unwrap()
                .collect::<rusqlite::Result<_>>()
                .unwrap();
            assert!(
                cols.iter().any(|c| c == "dedup_key"),
                "v20 应给 messages 加 dedup_key 列，实际列：{cols:?}"
            );
            let idx_sql: String = conn
                .query_row(
                    "SELECT sql FROM sqlite_master WHERE type = 'index' AND name = 'idx_messages_dedup'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                idx_sql.contains("WHERE dedup_key IS NOT NULL"),
                "唯一索引必须是部分索引，普通消息（dedup_key 为 NULL）不该被约束：{idx_sql}"
            );
        }
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        drop(store);
    }

    /// v21：会话任务清单表 `session_plan`（plan 是会话级单例，不进 messages）
    #[test]
    fn store_v21_creates_session_plan_table() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        {
            let conn = store.conn();
            let sql: String = conn
                .query_row(
                    "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'session_plan'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                sql.contains("items_json") && sql.contains("updated_at"),
                "v21 应建出 session_plan 表，实际：{sql}"
            );
        }
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        drop(store);
    }

    /// v29：知识真值裁决（kn_verdicts）与结构化出处（kn_provenance）两张表。
    #[test]
    fn store_v29_creates_kn_verdict_tables() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        {
            let conn = store.conn();
            let verdict_sql: String = conn
                .query_row(
                    "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'kn_verdicts'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                verdict_sql.contains("card_id")
                    && verdict_sql.contains("superseded_by")
                    && verdict_sql.contains("'unverified','confirmed','rejected','superseded'"),
                "v29 应建出 kn_verdicts 表，实际：{verdict_sql}"
            );
            let prov_sql: String = conn
                .query_row(
                    "SELECT sql FROM sqlite_master WHERE type = 'table' AND name = 'kn_provenance'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                prov_sql.contains("verify_mode") && prov_sql.contains("DEFAULT 'pending'"),
                "v29 应建出 kn_provenance 表，实际：{prov_sql}"
            );
        }
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        drop(store);
    }
}
