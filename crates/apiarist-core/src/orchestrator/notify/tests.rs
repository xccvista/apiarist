use super::*;
use crate::state::{ScopeInput, Store, TaskEventInput, TaskInput};
use std::sync::Arc;

/// 临时库 + 默认项目；返回 (store, 临时目录) 供测试结束清理。
///
/// v26：补投逻辑会让首跑 drain 给「基线前已终态的 scope」补通知，
/// 本文件的旧用例都在建基线**之后**才产生终态事件，不受影响；
/// 补投行为本身由 restart_catches_up_missed_terminal_notification 专测。
fn temp_store() -> (Arc<Store>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("apiarist-notify-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    store.ensure_default_project().unwrap();
    (store, dir)
}

#[test]
fn first_run_baselines_without_notifying() {
    let (store, dir) = temp_store();
    let orch = Orchestrator::new(store.clone());
    // 首跑：cursor=-1 → 建基线，不写任何通知。
    orch.drain_parent_notifications();
    assert!(orch.notify_cursor.load(Ordering::SeqCst) >= 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn terminal_event_notifies_parent_session() {
    let (store, dir) = temp_store();
    // 父会话 + 编排 + 带 parent_session_id 的子任务。
    let session = store
        .create_session("通知测试", None, None, None, Some("default"), "main")
        .unwrap();
    let scope = store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "测试编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 2,
            concurrency: 2,
            budget: &serde_json::json!({}),
            source: "session",
            notify_session: None,
        })
        .unwrap();
    let task = store
        .create_task(TaskInput {
            scope_id: &scope.id,
            title: "子任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: Some(&session.id),
            kind: "llm",
            command: None,
        })
        .unwrap();

    let orch = Orchestrator::new(store.clone());
    // 第一次 drain 建基线（此刻还没有终态事件）。
    orch.drain_parent_notifications();
    // 追加一个终态事件 → 第二次 drain 应通知父会话。
    store
        .append_task_event(TaskEventInput {
            project_id: "default",
            scope_id: Some(&scope.id),
            task_id: Some(&task.id),
            kind: "task.verified",
            category: "terminal",
            message: "验证通过",
            payload: None,
            dedupe_key: None,
        })
        .unwrap();
    store.finish_task(&task.id, "verified", None).unwrap();
    orch.drain_parent_notifications();

    let msgs = store.list_messages(&session.id, None).unwrap();
    assert!(
        msgs.iter()
            .any(|m| m.kind == "system" && m.content.contains("编排进度")),
        "父会话应收到编排进度通知，实际消息：{:?}",
        msgs.iter()
            .map(|m| (&m.kind, &m.content))
            .collect::<Vec<_>>()
    );
    let notify = msgs
        .iter()
        .find(|m| m.kind == "system" && m.content.contains("编排进度"))
        .unwrap();
    assert!(notify.content.contains("子任务") && notify.content.contains("已验证"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn scope_without_parent_session_is_skipped() {
    let (store, dir) = temp_store();
    // 编排 + 子任务，但子任务没有父会话（UI / CLI 创建的场景）→ 不通知、不报错。
    let scope = store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "无父会话编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 1,
            concurrency: 1,
            budget: &serde_json::json!({}),
            source: "manual",
            notify_session: None,
        })
        .unwrap();
    let task = store
        .create_task(TaskInput {
            scope_id: &scope.id,
            title: "子任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    let orch = Orchestrator::new(store.clone());
    orch.drain_parent_notifications();
    store
        .append_task_event(TaskEventInput {
            project_id: "default",
            scope_id: Some(&scope.id),
            task_id: Some(&task.id),
            kind: "task.verified",
            category: "terminal",
            message: "验证通过",
            payload: None,
            dedupe_key: None,
        })
        .unwrap();
    orch.drain_parent_notifications(); // 不 panic 即通过
    let _ = std::fs::remove_dir_all(&dir);
}

/// v26：重启补投——内核停摆期间已终态的 scope，首跑 drain 给父会话补一条
/// 聚合通知（基线不回补逐事件，但积压盲区必须补），且重复首跑不重复落。
#[test]
fn restart_catches_up_missed_terminal_notification() {
    let (store, dir) = temp_store();
    let session = store
        .create_session("补投测试", None, None, None, Some("default"), "main")
        .unwrap();
    let scope = store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "停摆期编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 2,
            concurrency: 2,
            budget: &serde_json::json!({}),
            source: "session",
            notify_session: None,
        })
        .unwrap();
    let task = store
        .create_task(TaskInput {
            scope_id: &scope.id,
            title: "停摆期任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: Some(&session.id),
            kind: "llm",
            command: None,
        })
        .unwrap();
    // 模拟「内核停摆期间完成的任务」：基线建立前已是终态。
    store.finish_task(&task.id, "verified", None).unwrap();

    let orch = Orchestrator::new(store.clone());
    orch.drain_parent_notifications();

    let msgs = store.list_messages(&session.id, None).unwrap();
    let notified: Vec<_> = msgs
        .iter()
        .filter(|m| m.kind == "system" && m.content.contains("编排进度"))
        .collect();
    assert_eq!(
        notified.len(),
        1,
        "重启后应补且只补一条聚合通知，实际 {}",
        notified.len()
    );
    assert!(notified[0].content.contains("停摆期任务"));

    // 再 drain 一轮（游标已建）不重复补。
    orch.drain_parent_notifications();
    let msgs = store.list_messages(&session.id, None).unwrap();
    assert_eq!(
        msgs.iter()
            .filter(|m| m.kind == "system" && m.content.contains("编排进度"))
            .count(),
        1,
        "补投必须幂等"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
