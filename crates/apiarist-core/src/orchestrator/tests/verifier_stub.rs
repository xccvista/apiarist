//! 核对编排测试专用的脚本化核对器：按脚本依次返回 Pass / Fail / Unknown / Err，
//! 并独立控制 `can_verify` 开关（验证不可用时不调模型、恢复后可接上）。

use serde_json::json;
use std::collections::VecDeque;
use std::sync::{
    atomic::{AtomicBool, AtomicUsize, Ordering},
    Mutex,
};

use crate::sync_ext::MutexExt;
use crate::worker::{
    ExecCtx, TaskResult, VerifyOutcome, VerifyVerdict, WindowBatch, WindowOutcome, WorkOutcome,
    WorkerBackend,
};

pub(super) fn outcome(verdict: VerifyVerdict, reason: &str) -> VerifyOutcome {
    VerifyOutcome {
        verdict,
        reason: reason.to_string(),
        model: "review-small".into(),
        independent: true,
        review_fallback_reason: None,
    }
}

pub(super) struct ScriptedVerifier {
    can_verify: AtomicBool,
    calls: AtomicUsize,
    script: Mutex<VecDeque<anyhow::Result<VerifyOutcome>>>,
}

impl ScriptedVerifier {
    pub(super) fn new(script: Vec<anyhow::Result<VerifyOutcome>>) -> Self {
        Self {
            can_verify: AtomicBool::new(true),
            calls: AtomicUsize::new(0),
            script: Mutex::new(VecDeque::from(script)),
        }
    }

    pub(super) fn set_can_verify(&self, on: bool) {
        self.can_verify.store(on, Ordering::SeqCst);
    }

    pub(super) fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl WorkerBackend for ScriptedVerifier {
    fn available(&self) -> bool {
        true
    }

    fn can_verify(&self, _task: &crate::state::TaskRow) -> bool {
        self.can_verify.load(Ordering::SeqCst)
    }

    fn execute<'a>(
        &'a self,
        _task: &'a crate::state::TaskRow,
        _scope: &'a crate::state::ScopeRow,
        _ctx: ExecCtx<'a>,
    ) -> futures_util::future::BoxFuture<'a, anyhow::Result<WorkOutcome>> {
        Box::pin(async move {
            Ok(WorkOutcome {
                result: TaskResult {
                    kind: "model".into(),
                    status: "succeeded".into(),
                    summary: "脚本核对器测试中不应触发执行".into(),
                    data: json!({}),
                    artifacts: Vec::new(),
                },
            })
        })
    }

    fn verify<'a>(
        &'a self,
        _task: &'a crate::state::TaskRow,
        _scope: &'a crate::state::ScopeRow,
    ) -> futures_util::future::BoxFuture<'a, anyhow::Result<VerifyOutcome>> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let next = self
            .script
            .lock_recover()
            .pop_front()
            .unwrap_or_else(|| Ok(outcome(VerifyVerdict::Pass, "脚本耗尽后默认通过")));
        Box::pin(async move { next })
    }

    fn verify_window<'a>(
        &'a self,
        batch: &'a WindowBatch,
    ) -> futures_util::future::BoxFuture<'a, anyhow::Result<WindowOutcome>> {
        Box::pin(async move {
            Ok(WindowOutcome {
                summary: format!("窗口内 {} 条事件未见异常", batch.events.len()),
                model: "review-small".into(),
            })
        })
    }
}
