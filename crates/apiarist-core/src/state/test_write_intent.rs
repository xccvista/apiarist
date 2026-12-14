//! 状态库测试：write_intent（第 1/1 片）。

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;
    use rusqlite::params;

    #[test]
    fn write_intent_arbitrates_conflicts_and_reclaims_expired() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let path = "/tmp/shared/report.md";

        let first = store
            .claim_write_intent("s1", path, Some("hash-a"), None)
            .unwrap();
        let WriteIntentClaim::Granted(row) = first else {
            panic!("首个申请应获批");
        };
        assert_eq!(row.state, "pending");

        // 同会话重复申请：续期并返回同一行。
        let again = store
            .claim_write_intent("s1", path, Some("hash-a"), None)
            .unwrap();
        let WriteIntentClaim::Granted(again) = again else {
            panic!("同会话重复申请应获批");
        };
        assert_eq!(again.id, row.id);

        // 其他会话：冲突，不静默覆盖。
        let conflict = store
            .claim_write_intent("s2", path, Some("hash-b"), None)
            .unwrap();
        match conflict {
            WriteIntentClaim::Conflict { holder_session, .. } => assert_eq!(holder_session, "s1"),
            _ => panic!("其他会话应冲突"),
        }

        // 提交后释放路径。
        assert!(store.commit_write_intent(&row.id).unwrap());
        assert!(!store.commit_write_intent(&row.id).unwrap(), "重复提交无效");
        let next = store.claim_write_intent("s2", path, None, None).unwrap();
        let WriteIntentClaim::Granted(next) = next else {
            panic!("提交后其他会话应获批");
        };

        // 无 lease 的短写超过空闲阈值 → 回收后他人可写。
        {
            let conn = Connection::open(dir.join("apiarist.db")).unwrap();
            conn.execute(
                "UPDATE write_intents SET updated_at = ?2 WHERE id = ?1",
                params![next.id, now_ms() - WRITE_INTENT_STALE_MS - 1],
            )
            .unwrap();
        }
        assert!(store.reclaim_write_intents().unwrap() >= 1);
        let after = store.claim_write_intent("s1", path, None, None).unwrap();
        assert!(matches!(after, WriteIntentClaim::Granted(_)));

        // 显式 lease 到期同样回收。
        let held = store
            .claim_write_intent("s3", "/tmp/shared/other.md", None, Some(now_ms() - 1))
            .unwrap();
        assert!(matches!(held, WriteIntentClaim::Granted(_)));
        let conflict_lease = store
            .claim_write_intent("s4", "/tmp/shared/other.md", None, None)
            .unwrap();
        assert!(
            matches!(conflict_lease, WriteIntentClaim::Granted(_)),
            "过期 lease 应被回收"
        );

        let listed = store.list_write_intents(Some(path), None, 50).unwrap();
        assert!(!listed.is_empty());
    }

    #[test]
    fn write_intent_explicit_lease_upgrade_and_fifo_queue() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let path = "/tmp/shared/long-task.md";

        let first = store
            .claim_write_intent("s1", path, Some("hash"), None)
            .unwrap();
        let WriteIntentClaim::Granted(row) = first else {
            panic!("首个申请应获批");
        };
        // s2 / s3 冲突后按到达顺序排队。
        match store.claim_write_intent("s2", path, None, None).unwrap() {
            WriteIntentClaim::Conflict {
                queue_position,
                queued_intent_id,
                ..
            } => {
                assert_eq!(queue_position, 1);
                assert!(queued_intent_id.is_some());
            }
            _ => panic!("s2 应排队"),
        }
        match store.claim_write_intent("s3", path, None, None).unwrap() {
            WriteIntentClaim::Conflict { queue_position, .. } => assert_eq!(queue_position, 2),
            _ => panic!("s3 应排队"),
        }

        // 只有持有者能显式升级 lease。
        assert!(!store.upgrade_write_intent(&row.id, "s2", 300_000).unwrap());
        assert!(store.upgrade_write_intent(&row.id, "s1", 300_000).unwrap());
        let pending = store
            .list_write_intents(Some(path), Some("pending"), 10)
            .unwrap();
        assert!(pending[0].lease_until.unwrap() > now_ms() + 250_000);

        // 越界按上限夹紧。
        assert!(store.upgrade_write_intent(&row.id, "s1", i64::MAX).unwrap());
        let pending = store
            .list_write_intents(Some(path), Some("pending"), 10)
            .unwrap();
        assert!(pending[0].lease_until.unwrap() <= now_ms() + WRITE_INTENT_MAX_LEASE_MS + 1_000);

        // 释放后，非队头仍排队，队头 s2 重试即获准。
        assert!(store.commit_write_intent(&row.id).unwrap());
        assert!(matches!(
            store.claim_write_intent("s3", path, None, None).unwrap(),
            WriteIntentClaim::Conflict {
                queue_position: 2,
                ..
            }
        ));
        assert!(matches!(
            store.claim_write_intent("s2", path, None, None).unwrap(),
            WriteIntentClaim::Granted(_)
        ));
        let queued = store
            .list_write_intents(Some(path), Some("queued"), 10)
            .unwrap();
        assert_eq!(queued.len(), 1, "获准会话应退出队列");
        assert_eq!(queued[0].session_id, "s3");
    }

    #[cfg(windows)]
    #[test]
    fn windows_path_aliases_share_one_writer_and_query_key() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        for (extended, plain) in [
            (r"\\?\D:\工作 区\Note.md", "d:/工作 区/note.md"),
            (r"\\?\UNC\server\share\Note.md", r"\\SERVER\share\note.md"),
        ] {
            let first = store
                .claim_write_intent("s1", extended, None, None)
                .unwrap();
            let second = store.claim_write_intent("s2", plain, None, None).unwrap();

            assert!(matches!(first, WriteIntentClaim::Granted(_)));
            assert!(
                matches!(second, WriteIntentClaim::Conflict { holder_session, .. } if holder_session == "s1")
            );
            let queued = store
                .list_write_intents(Some(extended), Some("queued"), 10)
                .unwrap();
            assert_eq!(queued.len(), 1);
            assert_eq!(queued[0].session_id, "s2");
        }
    }
}
