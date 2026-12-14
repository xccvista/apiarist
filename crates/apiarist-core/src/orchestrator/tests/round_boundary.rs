//! orchestrator 测试：轮次边界报告合并 + 水位补投（C5）。

use super::{scope, setup};
use crate::orchestrator::Orchestrator;
use crate::state::{TaskEventInput, TaskInput};
use serde_json::json;

#[test]
fn round_report_aggregates_terminal_tasks_per_scope() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = scope(&store, 60_000, 60_000);
    let t1 = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "一",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    let t2 = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "二",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    store.finish_task(&t1.id, "verified", None).unwrap();
    store.finish_task(&t2.id, "failed", None).unwrap();
    // 终态事件（与 finish_task 落库同形）。
    for (t, kind) in [(&t1, "task.verified"), (&t2, "task.failed")] {
        store
            .append_task_event(TaskEventInput {
                project_id: "default",
                scope_id: Some(&sid),
                task_id: Some(&t.id),
                kind,
                category: "control",
                message: "终态",
                payload: None,
                dedupe_key: Some(&format!("seed-{}-{}", t.id, kind)),
            })
            .unwrap();
    }

    engine.merge_round_boundaries(0).unwrap();
    let events = store.list_task_events("default", 100).unwrap();
    let reports: Vec<_> = events
        .iter()
        .filter(|e| e.kind == "scheduler.round_report")
        .collect();
    assert_eq!(reports.len(), 1, "同 scope 一轮只出一条合并报告");
    assert_eq!(reports[0].payload.as_ref().unwrap()["terminal"], json!(2));
    drop(engine);
    drop(store);
}

#[test]
fn round_report_skips_non_terminal_tasks() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = scope(&store, 60_000, 60_000);
    let t = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "进行中",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    store
        .append_task_event(TaskEventInput {
            project_id: "default",
            scope_id: Some(&sid),
            task_id: Some(&t.id),
            kind: "task.started",
            category: "control",
            message: "启动",
            payload: None,
            dedupe_key: Some("seed-started"),
        })
        .unwrap();
    engine.merge_round_boundaries(0).unwrap();
    let events = store.list_task_events("default", 100).unwrap();
    assert!(
        !events.iter().any(|e| e.kind == "scheduler.round_report"),
        "非终态任务不得进轮次报告"
    );
    drop(engine);
    drop(store);
}

#[test]
fn drain_outbox_advances_watermark_and_never_replays() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    // 基线水位 = 建库最大 created_at（空库 = 0）。
    assert_eq!(
        engine
            .delivered_cursor
            .load(std::sync::atomic::Ordering::SeqCst),
        0
    );
    // 落一条 outbox 事件（append_task_event 同事务写 outbox）。
    store
        .append_task_event(TaskEventInput {
            project_id: "default",
            scope_id: None,
            task_id: None,
            kind: "task.verified",
            category: "control",
            message: "m",
            payload: None,
            dedupe_key: Some("k-outbox"),
        })
        .unwrap();
    engine.drain_outbox();
    let cursor = engine
        .delivered_cursor
        .load(std::sync::atomic::Ordering::SeqCst);
    assert!(cursor > 0, "投递后水位应推进：{cursor}");
    // 再 drain 一次：无新事件，水位不动（不重放）。
    engine.drain_outbox();
    assert_eq!(
        engine
            .delivered_cursor
            .load(std::sync::atomic::Ordering::SeqCst),
        cursor,
        "无新事件水位不得回退或重复推进"
    );
    drop(engine);
    drop(store);
}
