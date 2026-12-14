//! orchestrator 测试：租约阶梯与合并窗口核对。

use super::{expire_lease, expire_window, scope, setup, FakeWorker};
use crate::orchestrator::Orchestrator;
use crate::state::{TaskEventInput, TaskInput};
use std::sync::Arc;
use std::time::Duration;

#[test]
fn lease_ladder_goes_suspect_probe_cancel() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = scope(&store, 60_000, 60_000);
    let task = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "假死",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    let now = chrono::Utc::now().timestamp_millis();
    // 租约已过期。
    store.start_task(&task.id, now - 1_000, 60_000).unwrap();

    engine.tick().unwrap();
    let t = store.get_task(&task.id).unwrap().unwrap();
    assert_eq!(t.watchdog, "suspect");
    assert_eq!(t.status, "running");
    expire_lease(&store, &task.id);

    engine.tick().unwrap();
    assert_eq!(store.get_task(&task.id).unwrap().unwrap().watchdog, "probe");
    expire_lease(&store, &task.id);

    engine.tick().unwrap();
    assert_eq!(
        store.get_task(&task.id).unwrap().unwrap().status,
        "cancelled"
    );
    let events = store.list_task_events("default", 100).unwrap();
    for k in ["task.suspect", "task.probe", "task.cancelled"] {
        assert!(events.iter().any(|e| e.kind == k), "缺少事件 {k}");
    }
}

/// 看门狗判取消时必须**置位取消句柄**，不能只改库状态。
///
/// 缺口是真实发生过的：任务被 tick 判成 cancelled 后，执行中的 worker 循环感知不到，
/// 要跑满总预算才结束——那段时间预算照烧，结果最后仍以 `late_artifact` 丢弃。
/// `orch_cancel` 那条路径早就接了取消通道，看门狗这条没有。
#[test]
fn watchdog_cancel_signals_the_running_loop() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = scope(&store, 60_000, 60_000);
    let task = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "被看门狗掐掉",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();

    // 模拟「有一个执行中的 worker 循环」：登记后拿到它的取消接收端。
    let rx = crate::worker::register(&task.id, "sess-watchdog");
    assert!(!*rx.borrow(), "初始未取消");

    let now = chrono::Utc::now().timestamp_millis();
    store.start_task(&task.id, now - 1_000, 60_000).unwrap();
    // 走完 suspect → probe → cancelled 三级阶梯。
    for _ in 0..3 {
        expire_lease(&store, &task.id);
        engine.tick().unwrap();
    }
    assert_eq!(
        store.get_task(&task.id).unwrap().unwrap().status,
        "cancelled"
    );
    assert!(
        *rx.borrow(),
        "看门狗判取消后必须置位取消句柄，否则执行中的循环会空烧到预算用尽"
    );

    crate::worker::unregister(&task.id, "sess-watchdog");
}

#[test]
fn window_coalesces_into_single_deterministic_check() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = scope(&store, 60_000, 60_000);
    store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "窗口",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();

    engine.tick().unwrap();
    expire_window(&engine);
    engine.tick().unwrap();

    let events = store.list_task_events("default", 100).unwrap();
    assert!(events.iter().any(|e| e.kind == "scheduler.coalesced"));
    let verified = events
        .iter()
        .find(|e| e.kind == "scheduler.verified")
        .expect("缺少 scheduler.verified");
    let payload = verified.payload.as_ref().unwrap();
    assert_eq!(
        payload.get("mode").and_then(|v| v.as_str()),
        Some("deterministic")
    );
    assert_eq!(payload.get("modelCalls").and_then(|v| v.as_i64()), Some(0));
    // 一个窗口只产生一条 scheduler.verified，不逐条事件重复核对。
    assert_eq!(
        events
            .iter()
            .filter(|e| e.kind == "scheduler.verified")
            .count(),
        1
    );
    assert_eq!(engine.model_calls(), 0);
    // 节省口径（确定性降级）：窗口内 1 条事件本要逐条核对，全数省掉记 1。
    assert_eq!(engine.saved_inference(), 1);
}

#[tokio::test]
async fn window_verification_calls_model_once() {
    let (store, _dir) = setup();
    let engine = Orchestrator::with_backend(store.clone(), Arc::new(FakeWorker));
    let sid = scope(&store, 60_000, 60_000);
    store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "窗口",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    // 两条外部事件与任务事件同窗：窗口共 n=3 条，验证 LLM 路径的节省口径 n-1。
    store
        .append_task_event(TaskEventInput {
            project_id: "default",
            scope_id: Some(&sid),
            task_id: None,
            kind: "task.started",
            category: "control",
            message: "外部事件 a",
            payload: None,
            dedupe_key: Some("win-saved-a"),
        })
        .unwrap();
    store
        .append_task_event(TaskEventInput {
            project_id: "default",
            scope_id: Some(&sid),
            task_id: None,
            kind: "task.started",
            category: "control",
            message: "外部事件 b",
            payload: None,
            dedupe_key: Some("win-saved-b"),
        })
        .unwrap();

    engine.tick().unwrap();
    expire_window(&engine);
    engine.tick().unwrap();

    for _ in 0..100 {
        if store
            .list_task_events("default", 200)
            .unwrap()
            .iter()
            .any(|e| e.kind == "scheduler.verified")
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let events = store.list_task_events("default", 200).unwrap();
    let verified = events
        .iter()
        .find(|e| e.kind == "scheduler.verified")
        .expect("缺少 scheduler.verified");
    let payload = verified.payload.as_ref().unwrap();
    assert_eq!(payload.get("mode").and_then(|v| v.as_str()), Some("llm"));
    assert_eq!(payload.get("modelCalls").and_then(|v| v.as_i64()), Some(1));
    assert!(payload.get("summary").and_then(|v| v.as_str()).is_some());
    assert_eq!(engine.model_calls(), 1);
    // 节省口径（LLM 窗口）：n 条事件合并成 1 次调用，净省 n-1 = 2。
    assert_eq!(engine.saved_inference(), 2);
}
