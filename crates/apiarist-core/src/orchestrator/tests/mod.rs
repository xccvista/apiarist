//! orchestrator 测试：共享夹具与 FakeWorker。

use crate::state::{ScopeInput, ScopeRow, Store, TaskRow};
use crate::worker::{
    ExecCtx, TaskResult, VerifyOutcome, VerifyVerdict, WindowBatch, WindowOutcome, WorkOutcome,
    WorkerBackend,
};
use anyhow::Result;
use serde_json::json;
use std::sync::Arc;

use super::Orchestrator;

mod dag_gate;
mod delivery_dir;
mod human_answer;
mod human_flow;
mod notify_tool_e2e;
mod receipt;
mod round_boundary;
mod task_flow;
mod task_verify;
mod task_verify_epoch;
mod task_verify_gate;
mod verifier_stub;
mod wake;
mod window;

pub(super) fn setup() -> (Arc<Store>, crate::testkit::TempDir) {
    let dir = crate::testkit::temp_dir("orch-test");
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    store.ensure_default_project().unwrap();
    (store, dir)
}

pub(super) fn scope(store: &Store, lease: i64, budget: i64) -> String {
    store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "测试编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 5,
            concurrency: 3,
            budget: &json!({ "leaseMs": lease, "budgetMs": budget }),
            source: "manual",
            notify_session: None,
        })
        .unwrap()
        .id
}

/// 把合并窗口直接推进到「已到期」，避免测试真实等待 1500ms。
pub(super) fn expire_window(engine: &Orchestrator) {
    let mut w = engine.watch.lock().unwrap();
    assert!(w.1 > 0, "窗口内应已有待核对事件");
    w.2 = 0;
}

/// 模拟时间流逝：直接把租约改成过期（避免测试 sleep）。
pub(super) fn expire_lease(store: &Store, task_id: &str) {
    let conn = rusqlite::Connection::open(store_path(store)).unwrap();
    conn.execute(
        "UPDATE tasks SET lease_until = 0 WHERE id = ?1",
        rusqlite::params![task_id],
    )
    .unwrap();
}

/// D7 夹具：标准 human 决策节点 ask——选项 A/B，分支 A→「实现策略 A」、B→「实现策略 B」。
pub(super) fn ask_json() -> serde_json::Value {
    json!({
        "question": "选哪种退款策略？",
        "options": ["A", "B"],
        "multi": false,
        "branches": {
            "A": [{ "title": "实现策略 A" }],
            "B": [{ "title": "实现策略 B" }]
        }
    })
}

/// 把任务 updated_at 往前拨 ms 毫秒（模拟超时锚点到期，避免测试真实等待）。
pub(super) fn backdate_task(store: &Store, task_id: &str, ms: i64) {
    let conn = rusqlite::Connection::open(store_path(store)).unwrap();
    conn.execute(
        "UPDATE tasks SET updated_at = updated_at - ?2 WHERE id = ?1",
        rusqlite::params![task_id, ms],
    )
    .unwrap();
}

pub(super) fn store_path(store: &Store) -> std::path::PathBuf {
    store.path_for_test()
}

pub(super) struct FakeWorker;

impl WorkerBackend for FakeWorker {
    fn available(&self) -> bool {
        true
    }

    fn execute<'a>(
        &'a self,
        _task: &'a TaskRow,
        _scope: &'a ScopeRow,
        _ctx: ExecCtx<'a>,
    ) -> futures_util::future::BoxFuture<'a, Result<WorkOutcome>> {
        Box::pin(async move {
            Ok(WorkOutcome {
                result: TaskResult {
                    kind: "model".into(),
                    status: "succeeded".into(),
                    summary: "已完成报告".into(),
                    data: json!({ "model": "fake-model" }),
                    artifacts: vec![json!({ "kind": "worker_output", "text": "报告正文" })],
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
                reason: "证据与任务要求一致".into(),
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
                summary: format!("窗口内 {} 条事件未见异常", batch.events.len()),
                model: "fake-model".into(),
            })
        })
    }
}
