//! orchestrator 测试：worker 产出消费确认（C4 receipt + 幂等键）。

use super::{scope, setup};
use crate::orchestrator::Orchestrator;
use crate::state::TaskInput;
use crate::worker::WorkOutcome;
use serde_json::json;

use crate::state::{ScopeRow, TaskRow};
use crate::sync_ext::MutexExt;
use crate::worker::{
    ExecCtx, TaskResult, VerifyOutcome, VerifyVerdict, WindowBatch, WindowOutcome, WorkerBackend,
};
use anyhow::Result;
use std::sync::atomic::Ordering;
use std::time::Duration;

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

struct CountingWorker {
    calls: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl CountingWorker {
    fn new() -> std::sync::Arc<Self> {
        std::sync::Arc::new(Self {
            calls: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        })
    }
}

impl WorkerBackend for CountingWorker {
    fn available(&self) -> bool {
        true
    }
    fn execute<'a>(
        &'a self,
        _task: &'a TaskRow,
        _scope: &'a ScopeRow,
        _ctx: ExecCtx<'a>,
    ) -> futures_util::future::BoxFuture<'a, Result<WorkOutcome>> {
        self.calls
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Box::pin(async move {
            Ok(WorkOutcome {
                result: TaskResult {
                    kind: "model".into(),
                    status: "succeeded".into(),
                    summary: "已完成".into(),
                    data: json!({ "model": "fake-model" }),
                    artifacts: vec![json!({ "kind": "worker_output", "text": "正文" })],
                },
            })
        })
    }
    fn verify<'a>(
        &'a self,
        _task: &'a TaskRow,
        _scope: &'a ScopeRow,
    ) -> futures_util::future::BoxFuture<'a, Result<VerifyOutcome>> {
        Box::pin(async move {
            Ok(VerifyOutcome {
                verdict: VerifyVerdict::Pass,
                reason: "通过".into(),
                model: "fake-model".into(),
                independent: true,
                review_fallback_reason: None,
            })
        })
    }
    fn verify_window<'a>(
        &'a self,
        batch: &'a WindowBatch,
    ) -> futures_util::future::BoxFuture<'a, Result<WindowOutcome>> {
        Box::pin(async move {
            Ok(WindowOutcome {
                summary: format!("{} 条无异常", batch.events.len()),
                model: "fake-model".into(),
            })
        })
    }
}

#[tokio::test]
async fn stale_non_running_snapshot_is_not_dispatched() {
    let (store, _dir) = setup();
    let w = CountingWorker::new();
    let engine = Orchestrator::with_backend(store.clone(), w.clone());
    let sid = scope(&store, 60_000, 60_000);
    let t = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "防重入-非running",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    store
        .start_task(&t.id, chrono::Utc::now().timestamp_millis() + 60_000, 60_000)
        .unwrap();
    let scope_row = store.get_scope(&sid).unwrap().unwrap();
    let stale = store.get_task(&t.id).unwrap().unwrap();
    assert_eq!(stale.status, "running", "前置 running");
    store.finish_task(&t.id, "failed", None).unwrap();

    engine.dispatch_execution(stale, scope_row);
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert_eq!(
        w.calls.load(Ordering::SeqCst),
        0,
        "非 running 旧快照不得触发 execute"
    );
    assert!(
        !engine.executing.lock_recover().contains(&t.id),
        "executing 占位不应泄漏"
    );
    drop(engine);
    drop(store);
}

#[tokio::test]
async fn stale_epoch_snapshot_is_not_dispatched_even_when_db_running() {
    let (store, _dir) = setup();
    let w = CountingWorker::new();
    let engine = Orchestrator::with_backend(store.clone(), w.clone());
    let sid = scope(&store, 60_000, 60_000);
    let t = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "防重入-旧epoch",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    store
        .start_task(&t.id, chrono::Utc::now().timestamp_millis() + 60_000, 60_000)
        .unwrap();
    let scope_row = store.get_scope(&sid).unwrap().unwrap();
    let stale = store.get_task(&t.id).unwrap().unwrap();
    store.finish_task(&t.id, "failed", None).unwrap();
    assert!(store.retry_task(&t.id).unwrap(), "重开应成功");
    store
        .start_task(&t.id, chrono::Utc::now().timestamp_millis() + 60_000, 60_000)
        .unwrap();
    let cur = store.get_task(&t.id).unwrap().unwrap();
    assert_eq!(cur.status, "running", "新 epoch 为 running");
    assert_eq!(cur.epoch, stale.epoch + 1, "epoch 已加 1");

    engine.dispatch_execution(stale, scope_row);
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert_eq!(
        w.calls.load(Ordering::SeqCst),
        0,
        "epoch 过期的快照即使 DB 为 running 也不得执行 worker"
    );
    assert!(
        !engine.executing.lock_recover().contains(&t.id),
        "executing 占位应释放"
    );
    drop(engine);
    drop(store);
}

#[tokio::test]
async fn fresh_snapshot_runs_once_and_stale_snapshot_after_completion_is_ignored() {
    let (store, _dir) = setup();
    let w = CountingWorker::new();
    let engine = Orchestrator::with_backend(store.clone(), w.clone());
    let sid = scope(&store, 60_000, 60_000);
    let t = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "防重入-新鲜快照",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    store
        .start_task(&t.id, chrono::Utc::now().timestamp_millis() + 60_000, 60_000)
        .unwrap();
    let scope_row = store.get_scope(&sid).unwrap().unwrap();
    let fresh = store.get_task(&t.id).unwrap().unwrap();

    engine.dispatch_execution(fresh.clone(), scope_row.clone());
    // 等 worker 跑完并落库（running → verifying）。
    for _ in 0..100 {
        if w.calls.load(Ordering::SeqCst) >= 1
            && store.get_task(&t.id).unwrap().unwrap().status != "running"
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    assert_eq!(
        w.calls.load(Ordering::SeqCst),
        1,
        "正常快照应恰好执行一次"
    );
    assert_eq!(
        store.get_task(&t.id).unwrap().unwrap().status,
        "verifying",
        "worker 成功后应提交声明进入核对中"
    );

    // 任务已脱离 running：再用同一份旧 running 快照派发，守卫必须直接放弃。
    engine.dispatch_execution(fresh, scope_row);
    tokio::time::sleep(Duration::from_millis(300)).await;

    assert_eq!(
        w.calls.load(Ordering::SeqCst),
        1,
        "任务已完成后再次用旧 running 快照派发不得重跑"
    );
    assert!(
        !engine.executing.lock_recover().contains(&t.id),
        "守卫放弃后 executing 占位应释放"
    );
    assert_eq!(
        store.get_task(&t.id).unwrap().unwrap().status,
        "verifying",
        "重复派发不得改动已收敛的状态"
    );
    drop(engine);
    drop(store);
}
