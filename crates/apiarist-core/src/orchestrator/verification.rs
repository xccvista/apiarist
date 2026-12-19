//! 编排调度器：合并窗口与窗口级语义核对。

use crate::logging::LogErr;
use crate::state::TaskEventInput;

use crate::sync_ext::MutexExt;
use crate::worker::{WindowBatch, WindowEvent};
use anyhow::Result;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use super::consts::DEFAULT_WINDOW_MS;
use super::policy::count_external_events;
use super::types::Orchestrator;

impl Orchestrator {
    /// 睡眠 / 合并：窗口内的事件合并后**每个项目只核对一次**；
    /// 无事件不写库、不唤醒模型（睡眠零推理）。
    pub(super) fn coalesce(self: &Arc<Self>, now: i64) -> Result<()> {
        let last = self.store.max_task_event_seq()?;
        let mut w = self.watch.lock_recover();
        let (seen, count, window_end, window_from) = *w;
        if last > seen {
            // 只统计非 scheduler 事件，避免自身日志触发新的核对。
            let fresh = count_external_events(&self.store, seen, last)?;
            w.0 = last;
            if fresh > 0 {
                if count == 0 {
                    // 窗口起点 = 本次新事件之前的最大序号（首条新事件之前）。
                    w.3 = seen;
                }
                w.1 = count + fresh;
                if w.2 == 0 {
                    w.2 = now + DEFAULT_WINDOW_MS;
                }
            }
            return Ok(());
        }
        if w.1 > 0 && now >= window_end {
            let from = window_from;
            let until = seen;
            w.1 = 0;
            w.2 = 0;
            w.3 = 0;
            drop(w);

            // 按项目分组：窗口内每个项目只做一次概要核对，不逐条唤醒模型。
            let mut grouped: BTreeMap<String, Vec<WindowEvent>> = BTreeMap::new();
            for e in self.store.task_events_between(from, until)? {
                if e.category == "scheduler" {
                    continue;
                }
                // 单任务核对理由可能含受限知识，窗口模型没有该任务的授权。
                if let Some(id) = &e.scope_id {
                    if crate::knowledge::delivery::scope::protected(&self.store, id)? {
                        continue;
                    }
                }
                grouped.entry(e.project_id).or_default().push(WindowEvent {
                    seq: e.seq,
                    kind: e.kind,
                    category: e.category,
                    message: e.message,
                });
            }
            for (project_id, events) in grouped {
                let n = events.len() as i64;
                self.emit(TaskEventInput {
                    project_id: &project_id,
                    scope_id: None,
                    task_id: None,
                    kind: "scheduler.coalesced",
                    category: "scheduler",
                    message: &format!("合并窗口结束，{n} 条事件待核对"),
                    payload: Some(&json!({ "events": n, "windowMs": DEFAULT_WINDOW_MS })),
                    dedupe_key: Some(&format!("coalesced-{}-{}", project_id, now)),
                })
                .ignore_with_log("编排事件补记");
                self.verify_window(project_id, events, n, now);
            }
        }
        Ok(())
    }

    /// 合并窗口单次核对：有 worker 时一次 LLM 调用覆盖窗口内全部事件；
    /// 无 worker / 同步环境 / 调用失败时降级为确定性记录。
    /// 结论只写 `scheduler.verified` 事件，不改写任何任务终态。
    fn verify_window(
        self: &Arc<Self>,
        project_id: String,
        events: Vec<WindowEvent>,
        n: i64,
        now: i64,
    ) {
        let worker = match (self.worker_available(), self.worker.clone()) {
            (true, Some(w)) => w,
            _ => {
                // 节省口径：确定性核对零模型调用，整个窗口的逐事件核对全数省掉。
                self.window_saved_inference
                    .fetch_add(n.max(0), Ordering::SeqCst);
                self.emit_deterministic_verified(&project_id, n, now);
                return;
            }
        };
        // 同步测试 / 无运行时环境：不 spawn，退回确定性记录。
        if tokio::runtime::Handle::try_current().is_err() {
            self.window_saved_inference
                .fetch_add(n.max(0), Ordering::SeqCst);
            self.emit_deterministic_verified(&project_id, n, now);
            return;
        }
        {
            let mut set = self.window_verifying.lock_recover();
            if !set.insert(project_id.clone()) {
                // 同项目已有窗口核对在飞行中，本次只记录确定性结果。
                // 不在这里记节省：在飞窗口若走 LLM 会按 n-1 记账，这里再加会双计。
                drop(set);
                self.emit_deterministic_verified(&project_id, n, now);
                return;
            }
        }
        let engine = self.clone();
        let batch = WindowBatch {
            project_id: project_id.clone(),
            events,
        };
        tokio::spawn(async move {
            engine.window_model_calls.fetch_add(1, Ordering::SeqCst);
            let result = worker.verify_window(&batch).await;
            engine.window_verifying.lock_recover().remove(&project_id);
            match result {
                Ok(v) => {
                    // 节省口径：窗口批量核对把「逐事件一次调用」压成一次，
                    // 成功走模型时净省 n-1 次（界面「节省推理」的 LLM 侧来源）。
                    engine
                        .window_saved_inference
                        .fetch_add((n - 1).max(0), Ordering::SeqCst);
                    engine
                        .emit(TaskEventInput {
                            project_id: &project_id,
                            scope_id: None,
                            task_id: None,
                            kind: "scheduler.verified",
                            category: "scheduler",
                            message: &format!("窗口语义核对完成：{}", v.summary),
                            payload: Some(&json!({
                                "mode": "llm",
                                "model": v.model,
                                "summary": v.summary,
                                "events": n,
                                "modelCalls": 1,
                            })),
                            dedupe_key: Some(&format!("window-verified-{}-{}", project_id, now)),
                        })
                        .ignore_with_log("编排事件补记");
                }
                Err(e) => {
                    // 模型不可用不得阻断调度：降级并显式记录原因。
                    engine
                        .emit(TaskEventInput {
                            project_id: &project_id,
                            scope_id: None,
                            task_id: None,
                            kind: "scheduler.verified",
                            category: "scheduler",
                            message: "窗口语义核对失败，降级为确定性记录",
                            payload: Some(&json!({
                                "mode": "deterministic_fallback",
                                "error": e.to_string(),
                                "events": n,
                                "modelCalls": 0,
                            })),
                            dedupe_key: Some(&format!("window-verified-{}-{}", project_id, now)),
                        })
                        .ignore_with_log("编排事件补记");
                }
            }
        });
    }

    fn emit_deterministic_verified(&self, project_id: &str, n: i64, now: i64) {
        self.emit(TaskEventInput {
            project_id,
            scope_id: None,
            task_id: None,
            kind: "scheduler.verified",
            category: "scheduler",
            message: "确定性核对完成（未调用模型）",
            payload: Some(&json!({ "mode": "deterministic", "events": n, "modelCalls": 0 })),
            dedupe_key: Some(&format!("window-verified-{}-{}", project_id, now)),
        })
        .ignore_with_log("编排事件补记");
    }
}
