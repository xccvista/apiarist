//! 状态库测试：outbox 投递失败顺延与 C5 水位补投。
//! （test_orchestration.rs 只覆盖「写入 + delivered 一次」的正路，
//! 失败顺延 attempts / next_attempt_at 与水位游标语义在此补齐。）

#![cfg(test)]

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use crate::state::*;

    fn add_event(store: &Store, message: &str) {
        store
            .append_task_event(TaskEventInput {
                project_id: "default",
                scope_id: None,
                task_id: None,
                kind: "task",
                category: "scheduler",
                message,
                payload: None,
                dedupe_key: None,
            })
            .unwrap();
    }

    /// 事件写入同事务进 outbox；delivered 后不再取出（从 test_orchestration.rs 拆入）。
    #[test]
    fn outbox_is_written_with_events_and_delivered_once() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        add_event(&store, "睡眠");
        let pending = store.pending_outbox(10).unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].1, "task.event");
        store.mark_outbox_delivered(&pending[0].0).unwrap();
        assert!(store.pending_outbox(10).unwrap().is_empty());
    }

    #[test]
    fn failed_delivery_defers_retry_and_counts_attempts() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();
        add_event(&store, "睡眠");

        let pending = store.pending_outbox(10).unwrap();
        assert_eq!(pending.len(), 1, "失败前应有一条待投递事件");
        let id = pending[0].0.clone();

        store.mark_outbox_failed(&id).unwrap();
        assert!(
            store.pending_outbox(10).unwrap().is_empty(),
            "投递失败后 next_attempt_at 顺延，不应立刻被重新取走"
        );

        // 直查库验证失败记账：attempts 递增、next_attempt_at 确实被推后。
        let conn = store.conn();
        let attempts: i64 = conn
            .query_row(
                "SELECT attempts FROM outbox WHERE id = ?1",
                rusqlite::params![id],
                |r| r.get(0),
            )
            .unwrap();
        let next_at: i64 = conn
            .query_row(
                "SELECT next_attempt_at FROM outbox WHERE id = ?1",
                rusqlite::params![id],
                |r| r.get(0),
            )
            .unwrap();
        drop(conn);
        assert_eq!(attempts, 1, "首次失败应记 attempts=1");
        assert!(next_at > 0, "next_attempt_at 应被写为顺延时刻");

        // 把顺延时刻拨回过去（不真实等待 5s），验证重试路径能重新取到。
        let conn = store.conn();
        conn.execute(
            "UPDATE outbox SET next_attempt_at = 1 WHERE id = ?1",
            rusqlite::params![id],
        )
        .unwrap();
        drop(conn);
        let retried = store.pending_outbox(10).unwrap();
        assert_eq!(retried.len(), 1, "顺延到期后应能重新取到同一条事件");
        assert_eq!(retried[0].0, id, "重试取回的应是同一条 outbox 记录");
    }

    #[test]
    fn watermark_replay_skips_events_at_or_before_cursor() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        store.ensure_default_project().unwrap();

        // 空库基线：水位为 0。
        assert_eq!(
            store.max_outbox_created_at().unwrap(),
            0,
            "空库水位基线应为 0"
        );

        add_event(&store, "事件A");
        // 把 A 的 created_at 拨早 60s，确保水位游标与后续事件必然分属不同毫秒
        //（同毫秒会让 `created_at > after` 的严格比较变得不确定）。
        let conn = store.conn();
        conn.execute("UPDATE outbox SET created_at = created_at - 60000", [])
            .unwrap();
        let a_ts: i64 = conn
            .query_row("SELECT created_at FROM outbox", [], |r| r.get(0))
            .unwrap();
        drop(conn);

        add_event(&store, "事件B");

        // 水位补投：游标（A 的旧时刻）之前的事件不再出现，只有 A 之后的 B。
        let after = store.pending_outbox_after(a_ts, 10).unwrap();
        assert_eq!(after.len(), 1, "水位之后只应补投到事件B");
        assert_eq!(after[0].1, "task.event", "补投记录应带 outbox topic");

        // 游标推到全库最大：历史不重放。
        let max = store.max_outbox_created_at().unwrap();
        assert!(max > a_ts, "水位应随新事件推进");
        assert!(
            store.pending_outbox_after(max, 10).unwrap().is_empty(),
            "游标在全库最大时刻时不应重放任何历史事件"
        );
    }
}
