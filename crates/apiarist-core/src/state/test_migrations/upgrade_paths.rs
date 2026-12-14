//! 状态库测试：migrations · 升级路径（手工搭含数据的旧库再打开升级）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use crate::state::tests_common::*;
    use crate::state::*;

    /// v24/v25（台账 D3 / D9b）：先手工搭一个**含数据的 v23 旧库**（跑完 V2–V23
    /// 全部迁移常量并写入业务行，不走 Store::open），再打开升级（v24、v25 一并应用），
    /// 逐项断言：既有数据完好、新表存在且空、scopes 与 schedules 的 notify_session
    /// 回填 NULL、扩过的 CHECK（kind=human、status=skipped/awaiting_input）可写、
    /// 非法值仍被拒。
    #[test]
    fn store_v24_upgrades_v23_db_with_data_intact() {
        let dir = temp_dir();
        let db_path = dir.join("apiarist.db");
        {
            let conn = rusqlite::Connection::open(&db_path).unwrap();
            conn.execute_batch(BASE_SCHEMA).unwrap();
            conn.execute_batch(MIGRATION_LEDGER).unwrap();
            // 照 migrations.rs 的顺序逐版跑；v6 块内除常量外还有两句附加 ALTER
            // （sessions.project_id 与其索引），必须紧跟 V6——V19 的审计回填依赖它。
            for sql in [
                MIGRATION_V2,
                MIGRATION_V3,
                MIGRATION_V4,
                MIGRATION_V5,
                MIGRATION_V6,
            ] {
                conn.execute_batch(sql).unwrap();
            }
            conn.execute_batch(
                "ALTER TABLE sessions ADD COLUMN project_id TEXT;
                 CREATE INDEX IF NOT EXISTS idx_sessions_project ON sessions(project_id);",
            )
            .unwrap();
            for sql in [
                MIGRATION_V7,
                MIGRATION_V8,
                MIGRATION_V9,
                MIGRATION_V10,
                MIGRATION_V11,
                MIGRATION_V12,
                MIGRATION_V13,
                MIGRATION_V14,
                MIGRATION_V15,
                MIGRATION_V16,
                MIGRATION_V17,
                MIGRATION_V18,
                MIGRATION_V19,
                MIGRATION_V20,
                MIGRATION_V21,
                MIGRATION_V22,
                MIGRATION_V23,
            ] {
                conn.execute_batch(sql).unwrap();
            }
            conn.execute_batch(
                "INSERT INTO sessions(id, name, created_at, updated_at)
                 VALUES ('s1', '旧会话', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z'),
                        ('s2', 'worker: 旧任务', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z');
                 INSERT INTO scopes(id, project_id, name, mode, join_semantics, status,
                                    max_tasks, concurrency, budget_json, source, created_at, updated_at)
                 VALUES ('sc1', 'default', '旧编排', 'pipeline', 'all', 'running',
                         3, 2, '{}', 'session', 1, 1);
                 INSERT INTO tasks(id, scope_id, project_id, epoch, title, model, status,
                                   kind, command, created_at, updated_at)
                 VALUES ('t1', 'sc1', 'default', 1, '调研任务', NULL, 'running',
                         'llm', NULL, 1, 1),
                        ('t2', 'sc1', 'default', 1, '拉数据', NULL, 'verified',
                         'command', 'curl -fsSL x', 2, 2);
                 UPDATE tasks SET verdict = 'verified' WHERE id = 't2';
                 INSERT INTO settings(key, value_json, updated_at)
                 VALUES ('k1', '\"v1\"', '2026-01-01T00:00:00Z');
                 INSERT INTO schedules(id, project_id, pack_rev, flow, name, cron, created_at, updated_at)
                 VALUES ('sch1', 'default', 'r1', 'f1', '定时任务', '* * * * *', 1, 1);
                 INSERT INTO schema_version(version, applied_at) VALUES (23, '2026-01-01T00:00:00Z');",
            )
            .unwrap();
        }

        let store = Store::open(&db_path).unwrap();
        assert_eq!(store.schema_version().unwrap(), SCHEMA_VERSION);
        assert_eq!(
            store.settings_get("k1").unwrap(),
            Some(serde_json::json!("v1")),
            "settings 应原样保留"
        );
        {
            let conn = store.conn();
            let n: i64 = conn
                .query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get(0))
                .unwrap();
            assert_eq!(n, 2, "tasks 两行都应搬进重建后的表");
            let (title, status, kind, command, verdict): (
                String,
                String,
                String,
                Option<String>,
                Option<String>,
            ) = conn
                .query_row(
                    "SELECT title, status, kind, command, verdict FROM tasks WHERE id = 't2'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                )
                .unwrap();
            assert_eq!(title, "拉数据");
            assert_eq!(status, "verified");
            assert_eq!(kind, "command");
            assert_eq!(command.as_deref(), Some("curl -fsSL x"));
            assert_eq!(verdict.as_deref(), Some("verified"));
            let sname: String = conn
                .query_row("SELECT name FROM sessions WHERE id = 's1'", [], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(sname, "旧会话");
            // v28：出身按 name 前缀回填——前缀是派发侧留下的唯一痕迹。
            let kind_of = |id: &str| -> String {
                conn.query_row("SELECT kind FROM sessions WHERE id = ?1", [id], |r| {
                    r.get(0)
                })
                .unwrap()
            };
            assert_eq!(kind_of("s1"), "main", "普通会话回填 main");
            assert_eq!(kind_of("s2"), "worker", "worker: 前缀的会话回填 worker");
            let deps: i64 = conn
                .query_row("SELECT COUNT(*) FROM task_deps", [], |r| r.get(0))
                .unwrap();
            assert_eq!(deps, 0, "task_deps 应存在且为空");
            let outbox: i64 = conn
                .query_row("SELECT COUNT(*) FROM wake_outbox", [], |r| r.get(0))
                .unwrap();
            assert_eq!(outbox, 0, "wake_outbox 应存在且为空");
            let notify: Option<String> = conn
                .query_row(
                    "SELECT notify_session FROM scopes WHERE id = 'sc1'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(notify, None, "旧 scope 的 notify_session 应为 NULL");
            let sch_notify: Option<String> = conn
                .query_row(
                    "SELECT notify_session FROM schedules WHERE id = 'sch1'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(
                sch_notify, None,
                "v25 后旧定时行的 notify_session 应为 NULL"
            );
            // 扩过的 CHECK：human 决策节点与 skipped / awaiting_input 状态可写。
            conn.execute(
                "INSERT INTO tasks(id, scope_id, project_id, epoch, title, status, kind, created_at, updated_at)
                 VALUES ('t3', 'sc1', 'default', 1, '待确认', 'pending', 'human', 3, 3)",
                [],
            )
            .expect("kind=human 应可写");
            conn.execute("UPDATE tasks SET status = 'skipped' WHERE id = 't1'", [])
                .expect("skipped 应可写");
            conn.execute(
                "UPDATE tasks SET status = 'awaiting_input' WHERE id = 't2'",
                [],
            )
            .expect("awaiting_input 应可写");
            // 非法值仍被拒：CHECK 是真白名单，不是摆设。
            assert!(conn
                .execute_batch(
                    "INSERT INTO tasks(id, scope_id, project_id, epoch, title, status, kind, created_at, updated_at)
                     VALUES ('t4', 'sc1', 'default', 1, '坏状态', 'weird', 'llm', 4, 4);"
                )
                .is_err());
            assert!(conn
                .execute_batch(
                    "INSERT INTO tasks(id, scope_id, project_id, epoch, title, status, kind, created_at, updated_at)
                     VALUES ('t5', 'sc1', 'default', 1, '坏类型', 'pending', 'robot', 5, 5);"
                )
                .is_err());
            // v28 的 CHECK 同样是真白名单：出身写错在落库时就失败。
            assert!(conn
                .execute(
                    "INSERT INTO sessions(id, name, created_at, updated_at, kind)
                     VALUES ('s3', '坏出身', '2026-01-01T00:00:00Z', '2026-01-01T00:00:00Z', 'robot')",
                    [],
                )
                .is_err(), "kind=robot 应被 CHECK 拒掉");
        }
        drop(store);
    }
}
