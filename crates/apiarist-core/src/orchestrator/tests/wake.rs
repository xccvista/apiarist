//! D9 收敛侧接线：tick 的收敛判定走 converge_scope（同事务落唤醒凭据），
//! 收件人只由 scope.notify_session 决定；为空 → 收件箱 + warn，不静默丢弃。

use super::setup;
use crate::orchestrator::Orchestrator;
use crate::state::{ScopeInput, TaskEventInput, TaskInput};
use serde_json::json;

/// 建一个「万事俱备只欠收敛」的编排：单任务已 verified + 终态事件，tick 即判收敛。
fn converged_fixture(store: &crate::state::Store, notify_session: Option<&str>) -> String {
    let sid = store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "唤醒编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 1,
            concurrency: 1,
            budget: &json!({}),
            source: "session",
            notify_session,
        })
        .unwrap()
        .id;
    let tid = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "子任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap()
        .id;
    store.finish_task(&tid, "verified", None).unwrap();
    store
        .append_task_event(TaskEventInput {
            project_id: "default",
            scope_id: Some(&sid),
            task_id: Some(&tid),
            kind: "task.verified",
            category: "terminal",
            message: "验证通过",
            payload: None,
            dedupe_key: None,
        })
        .unwrap();
    sid
}

/// 有收件人：收敛同事务落 1 行 wake_outbox，收件人 = notify_session；重复 tick 不多行。
#[test]
fn convergence_wakes_notify_session_once() {
    let (store, _dir) = setup();
    let session = store
        .create_session("收件人", None, None, None, Some("default"), "main")
        .unwrap();
    let engine = Orchestrator::new(store.clone());
    let sid = converged_fixture(&store, Some(&session.id));

    engine.tick().unwrap();

    assert_eq!(store.get_scope(&sid).unwrap().unwrap().status, "done");
    let rows = store.pending_wake(8).unwrap();
    assert_eq!(rows.len(), 1, "收敛应同事务落 1 行唤醒凭据");
    assert_eq!(rows[0].session_id, session.id);
    assert_eq!(rows[0].reason, "scope_terminal");

    // 重复 tick：终态迁移守卫 + UNIQUE，凭据仍只有 1 行。
    engine.tick().unwrap();
    assert_eq!(store.pending_wake(8).unwrap().len(), 1);
}

/// 无收件人：不落唤醒行，但必须进收件箱（warn 日志同点发出），绝不静默丢弃。
#[test]
fn convergence_without_recipient_goes_to_inbox() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = converged_fixture(&store, None);

    engine.tick().unwrap();

    assert_eq!(store.get_scope(&sid).unwrap().unwrap().status, "done");
    assert!(
        store.pending_wake(8).unwrap().is_empty(),
        "无收件人不得落唤醒行"
    );
    let inbox = store
        .list_inbox_items(Some("default"), Some("pending"), None, 20)
        .unwrap();
    assert!(
        inbox
            .iter()
            .any(|i| i.source.as_deref() == Some("orchestration.wake")),
        "无收件人收敛必须进收件箱，实际：{:?}",
        inbox.iter().map(|i| &i.title).collect::<Vec<_>>()
    );
}
