//! orchestrator 测试：worker 产出消费确认（C4 receipt + 幂等键）。

use super::{scope, setup};
use crate::orchestrator::Orchestrator;
use crate::state::TaskInput;
use crate::worker::WorkOutcome;
use serde_json::json;

#[test]
fn settle_emits_receipt_event_with_idempotent_key() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = scope(&store, 60_000, 60_000);
    let task = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "写报告",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();

    // 直接收敛一次成功产出（不经 tick 调度，聚焦 settle 本身）。
    let out = WorkOutcome {
        result: crate::worker::TaskResult {
            kind: "model".into(),
            status: "succeeded".into(),
            summary: "已完成".into(),
            data: json!({ "model": "fake" }),
            artifacts: vec![json!({ "kind": "worker_output", "text": "正文" })],
        },
    };
    engine.settle_execution(&task, &Ok(out), None);

    let events = store.list_task_events("default", 100).unwrap();
    let receipts: Vec<_> = events.iter().filter(|e| e.kind == "task.receipt").collect();
    assert_eq!(receipts.len(), 1, "receipt 事件应恰好一条");
    let payload = receipts[0].payload.as_ref().expect("receipt 应带 payload");
    assert!(
        payload["receiptKey"]
            .as_str()
            .unwrap()
            .starts_with(&format!("receipt-{}", task.id)),
        "receiptKey 应含任务幂等键：{}",
        payload["receiptKey"]
    );
    drop(engine);
    drop(store);
}

#[test]
fn repeated_settle_of_same_epoch_is_idempotent() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = scope(&store, 60_000, 60_000);
    let task = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "幂等",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    let out = WorkOutcome {
        result: crate::worker::TaskResult {
            kind: "model".into(),
            status: "succeeded".into(),
            summary: "已完成".into(),
            data: json!({ "model": "fake" }),
            artifacts: vec![json!({ "kind": "worker_output", "text": "正文" })],
        },
    };
    engine.settle_execution(&task, &Ok(out.clone()), None);
    // 同一代际重复收敛（重试 / 双路径竞态）：receipt 不重复，产物不重复。
    engine.settle_execution(&task, &Ok(out), None);

    let events = store.list_task_events("default", 100).unwrap();
    let receipts: Vec<_> = events.iter().filter(|e| e.kind == "task.receipt").collect();
    assert_eq!(receipts.len(), 1, "同代际重复收敛不得重复落 receipt");
    let t = store.get_task(&task.id).unwrap().unwrap();
    let artifacts = t.artifacts.unwrap_or(json!([]));
    assert_eq!(
        artifacts.as_array().map(|a| a.len()).unwrap_or(0),
        1,
        "同代际重复收敛不得重复落产物"
    );
    drop(engine);
    drop(store);
}

#[test]
fn task_event_exists_reflects_dedupe_registration() {
    let (store, _dir) = setup();
    assert!(!store.task_event_exists("k1").unwrap());
    store
        .append_task_event(crate::state::TaskEventInput {
            project_id: "default",
            scope_id: None,
            task_id: None,
            kind: "x",
            category: "control",
            message: "m",
            payload: None,
            dedupe_key: Some("k1"),
        })
        .unwrap();
    assert!(store.task_event_exists("k1").unwrap());
    drop(store);
}
