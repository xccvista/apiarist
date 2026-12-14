//! D9 wake_outbox 存储层：收敛同事务落库、UNIQUE 幂等、投递标记。

use super::{ScopeInput, Store};
use serde_json::json;

fn temp_store() -> (Store, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("apiarist-wake-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    store.ensure_default_project().unwrap();
    (store, dir)
}

fn make_scope(store: &Store, name: &str) -> String {
    store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name,
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 1,
            concurrency: 1,
            budget: &json!({}),
            source: "session",
            notify_session: None,
        })
        .unwrap()
        .id
}

/// 主验收的存储侧证据：收敛置 done 与 wake_outbox 行同事务出现，字段齐且幂等键正确。
#[test]
fn converge_writes_scope_and_wake_row_together() {
    let (store, _dir) = temp_store();
    let sid = make_scope(&store, "收敛编排");
    assert!(store.converge_scope(&sid, "done", Some("sess-1")).unwrap());

    assert_eq!(store.get_scope(&sid).unwrap().unwrap().status, "done");
    let rows = store.pending_wake(8).unwrap();
    assert_eq!(rows.len(), 1, "收敛应落 1 行唤醒凭据");
    assert_eq!(rows[0].scope_id, sid);
    assert_eq!(rows[0].session_id, "sess-1");
    assert_eq!(rows[0].reason, "scope_terminal");
}

/// 无收件人（notify_session 为空）：不落唤醒行——收件箱兜底在编排侧（orchestrator/wake.rs）。
#[test]
fn converge_without_recipient_writes_no_row() {
    let (store, _dir) = temp_store();
    let sid = make_scope(&store, "无收件人编排");
    assert!(store.converge_scope(&sid, "failed", None).unwrap());
    assert!(store.pending_wake(8).unwrap().is_empty());
}

/// 幂等双保险：终态迁移守卫挡住第二次收敛；即便状态被外部改回，UNIQUE 键也挡住第二行。
#[test]
fn repeat_converge_never_produces_second_row() {
    let (store, _dir) = temp_store();
    let sid = make_scope(&store, "重复收敛编排");
    assert!(store.converge_scope(&sid, "done", Some("sess-1")).unwrap());
    // 重复收敛：已是终态，直接忽略。
    assert!(!store
        .converge_scope(&sid, "failed", Some("sess-1"))
        .unwrap());
    assert_eq!(store.pending_wake(8).unwrap().len(), 1);

    // 外部把状态改回 running（异常路径）：迁移守卫放行，但 dedupe_key UNIQUE 吞掉重复行。
    {
        let conn = store.conn();
        conn.execute(
            "UPDATE scopes SET status = 'running' WHERE id = ?1",
            rusqlite::params![sid],
        )
        .unwrap();
    }
    assert!(store.converge_scope(&sid, "done", Some("sess-1")).unwrap());
    assert_eq!(
        store.pending_wake(8).unwrap().len(),
        1,
        "UNIQUE 幂等不得产生第二行"
    );
}

/// 投递生命周期：未投递行按创建序取出，标记后不再出现（relay 的续投依据）。
#[test]
fn pending_wake_marks_delivered() {
    let (store, _dir) = temp_store();
    let a = make_scope(&store, "编排A");
    let b = make_scope(&store, "编排B");
    store.converge_scope(&a, "done", Some("sess-a")).unwrap();
    store.converge_scope(&b, "failed", Some("sess-b")).unwrap();

    let rows = store.pending_wake(8).unwrap();
    assert_eq!(rows.len(), 2);
    store.mark_wake_delivered(rows[0].id).unwrap();
    let left = store.pending_wake(8).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].scope_id, b);
}

/// 收敛语义守卫：done / failed 之外的迁移不走本入口（仍走 set_scope_status）。
#[test]
fn converge_rejects_non_terminal_status() {
    let (store, _dir) = temp_store();
    let sid = make_scope(&store, "守卫编排");
    assert!(store.converge_scope(&sid, "stopped", None).is_err());
    // 守卫拒绝不得留下半截写入。
    assert_eq!(store.get_scope(&sid).unwrap().unwrap().status, "running");
    assert!(store.pending_wake(8).unwrap().is_empty());
}
