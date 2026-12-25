//! ADR 0041 D3：`task.verify_stalled` 父会话通知触发与防过期通知（VT-20）。

use super::*;
use crate::state::{ScopeInput, ScopeRow, Store, TaskEventInput, TaskInput};
use serde_json::json;
use std::path::PathBuf;
use std::sync::{atomic::Ordering, Arc};

struct Fixture {
    _dir: PathBuf,
    store: Arc<Store>,
    session_id: String,
    scope: ScopeRow,
    task_id: String,
}

fn make_fixture() -> Fixture {
    let dir = std::env::temp_dir().join(format!("apiarist-stall-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    store.ensure_default_project().unwrap();
    let session = store
        .create_session("父会话", None, None, None, Some("default"), "main")
        .unwrap();
    let scope = store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "核对挂起通知编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 4,
            concurrency: 2,
            budget: &json!({}),
            source: "session",
            notify_session: None,
        })
        .unwrap();
    let task = store
        .create_task(TaskInput {
            scope_id: &scope.id,
            title: "阻塞的卡点任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: Some(&session.id),
            kind: "llm",
            command: None,
        })
        .unwrap();
    store
        .start_task(
            &task.id,
            chrono::Utc::now().timestamp_millis() + 60_000,
            60_000,
        )
        .unwrap();
    store
        .submit_claim(
            &task.id,
            &json!({"status": "succeeded"}),
            &json!([{"kind": "task_result"}]),
        )
        .unwrap();
    assert_eq!(
        store.get_task(&task.id).unwrap().unwrap().status,
        "verifying",
        "夹具任务须处于 verifying"
    );
    Fixture {
        _dir: dir,
        store,
        session_id: session.id,
        scope,
        task_id: task.id,
    }
}

fn stall_event(store: &Store, scope: &ScopeRow, task_id: &str) -> i64 {
    let payload = json!({"attempts": 3});
    store
        .append_task_event(TaskEventInput {
            project_id: "default",
            scope_id: Some(&scope.id),
            task_id: Some(task_id),
            kind: "task.verify_stalled",
            category: "control",
            message: "核对重试 3 次仍无结论，已挂起等待人工裁决",
            payload: Some(&payload),
            dedupe_key: None,
        })
        .unwrap()
        .expect("非去重键冲突应写入事件并返回 seq")
}

fn stall_notices(store: &Store, session_id: &str) -> Vec<crate::state::MessageRow> {
    store
        .list_messages(session_id, None)
        .unwrap()
        .into_iter()
        .filter(|m| m.content.contains("编排核对挂起"))
        .collect()
}

#[test]
fn verify_stalled_notifies_parent_once_and_advances_cursor() {
    // Arrange：先建基线游标，再产生挂起事件。
    let f = make_fixture();
    let orch = Orchestrator::new(f.store.clone());
    orch.drain_parent_notifications();

    // Act：连续 drain 三次验证幂等。
    let seq = stall_event(&f.store, &f.scope, &f.task_id);
    for _ in 0..3 {
        orch.drain_parent_notifications();
    }

    // Assert
    let notices = stall_notices(&f.store, &f.session_id);
    assert_eq!(notices.len(), 1, "同一挂起事件重复 drain 只能通知一次");
    assert!(notices[0].content.contains("阻塞的卡点任务"));
    assert!(notices[0].content.contains("orchestration/task/verdict"));
    assert!(
        notices[0].content.contains("failed"),
        "人工判失败兜底路径须写明"
    );
    assert_eq!(notices[0].kind, "system");
    assert!(
        orch.notify_cursor.load(Ordering::SeqCst) >= seq,
        "通知游标必须越过已消费的挂起事件"
    );
}

#[test]
fn stale_verify_stalled_does_not_notify_after_task_left_verifying() {
    // Arrange
    let f = make_fixture();
    let orch = Orchestrator::new(f.store.clone());
    orch.drain_parent_notifications();
    stall_event(&f.store, &f.scope, &f.task_id);

    // Act：通知发送前任务已被人工判 failed（不再是 verifying）。
    assert!(f
        .store
        .finish_task_if_status(&f.task_id, "failed", Some("failed"), "verifying")
        .unwrap());
    orch.drain_parent_notifications();

    // Assert
    assert!(
        stall_notices(&f.store, &f.session_id).is_empty(),
        "任务已脱离 verifying 后不得再发误导性的核对挂起提醒"
    );
}

#[test]
fn partial_stall_notice_omits_already_resolved_tasks() {
    // Arrange：同一编排两个任务均挂起，其中一个在通知前已判 verified。
    let f = make_fixture();
    let task2 = f
        .store
        .create_task(TaskInput {
            scope_id: &f.scope.id,
            title: "已被救活的二号任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: Some(&f.session_id),
            kind: "llm",
            command: None,
        })
        .unwrap();
    f.store
        .start_task(
            &task2.id,
            chrono::Utc::now().timestamp_millis() + 60_000,
            60_000,
        )
        .unwrap();
    f.store
        .submit_claim(
            &task2.id,
            &json!({"status":"succeeded"}),
            &json!([{"kind":"file"}]),
        )
        .unwrap();
    let orch = Orchestrator::new(f.store.clone());
    orch.drain_parent_notifications();
    stall_event(&f.store, &f.scope, &f.task_id);
    stall_event(&f.store, &f.scope, &task2.id);

    // Act
    assert!(f
        .store
        .finish_task_if_status(&task2.id, "verified", Some("verified"), "verifying")
        .unwrap());
    orch.drain_parent_notifications();

    // Assert
    let notices = stall_notices(&f.store, &f.session_id);
    assert_eq!(notices.len(), 1, "同 scope 挂起合并为一条父会话通知");
    assert!(notices[0].content.contains("阻塞的卡点任务"));
    assert!(
        !notices[0].content.contains("已被救活的二号任务"),
        "已解决的任务不出现在挂起清单里"
    );
}
