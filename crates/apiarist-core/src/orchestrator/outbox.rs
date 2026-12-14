//! 编排调度器：outbox 投递、事件写入与租约续期。

use crate::logging::LogErr;

use crate::state::{Store, TaskEventInput};
use anyhow::Result;
use serde_json::json;
use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use super::types::Orchestrator;

impl Orchestrator {
    /// 事务性 outbox → 进程内通知总线。无订阅者时仍标记投递，界面走 `event/list` 回查。
    ///
    /// C5 水位补投：投递游标只进不退（`delivered_cursor`），每轮只投
    /// 「游标之后的新事件」；客户端断线重连后由 `event/list` 按 seq 补历史，
    /// 总线不重复重放。游标初值 = 建库时最大 seq（历史事件不补投，防风暴，
    /// 与父会话通知首跑基线同口径）。
    pub(super) fn drain_outbox(&self) {
        let cursor = self.delivered_cursor.load(Ordering::SeqCst);
        let pending = match self.store.pending_outbox_after(cursor, 64) {
            Ok(p) => p,
            Err(e) => {
                log::warn!("outbox 读取失败: {e}");
                return;
            }
        };
        if pending.is_empty() {
            return;
        }
        for (id, _topic, payload) in &pending {
            let frame = json!({ "method": "orchestration/event", "params": payload });
            if self.out.send(frame.to_string()).is_err() {
                // 无在线客户端不是失败：快照已落库，游标照常推进
                //（重连补投走 event/list，不重放总线）。
            }
            self.store
                .mark_outbox_delivered(id)
                .ignore_with_log("outbox 送达标记");
        }
        // 水位推进到本批最大 created_at（pending_outbox_after 按升序返回，
        // 批内最大值即水位上限）；下一轮只投水位之后的新事件。
        let max_created = pending
            .last()
            .map(|_| self.store.max_outbox_created_at().unwrap_or(cursor))
            .unwrap_or(cursor)
            .max(cursor);
        self.delivered_cursor.store(max_created, Ordering::SeqCst);
    }

    /// 编排事件的统一写入口。入参结构与 `append_task_event` 同形，直接转发。
    pub(super) fn emit(&self, event: TaskEventInput<'_>) -> Result<Option<i64>> {
        self.store.append_task_event(event)
    }

    /// C5 轮次边界报告合并：把游标之后新出现的**终态任务事件**聚合成
    /// `scheduler.round_report` 事件（每 scope 每轮一条，dedupe 键 = 游标）。
    /// 无新终态不发事件（零报告零成本）；事件只追加，不改任何任务状态。
    /// 终态判定以**任务行状态**为准（事件只是线索）：按事件里的 task_id
    /// 回查任务行，仍处终态才计入——避免把中间态事件误报成终态。
    pub(super) fn merge_round_boundaries(&self, cursor: i64) -> Result<()> {
        let events = self.store.task_events_between(cursor, i64::MAX)?;
        let mut by_scope: BTreeMap<String, (String, usize)> = BTreeMap::new();
        for e in events {
            if e.category == "scheduler" {
                continue;
            }
            let Some(task_id) = e.task_id.as_deref() else {
                continue;
            };
            // 回查任务行：只有真终态才计入轮次报告。
            let terminal = self
                .store
                .get_task(task_id)
                .ok()
                .flatten()
                .map(|t| {
                    matches!(
                        t.status.as_str(),
                        "verified" | "failed" | "cancelled" | "skipped"
                    )
                })
                .unwrap_or(false);
            if !terminal {
                continue;
            }
            if let Some(scope_id) = e.scope_id.as_deref() {
                let entry = by_scope
                    .entry(scope_id.to_string())
                    .or_insert_with(|| (e.project_id.clone(), 0));
                entry.1 += 1;
            }
        }
        for (scope_id, (project_id, n)) in by_scope {
            self.emit(TaskEventInput {
                project_id: project_id.as_str(),
                scope_id: Some(&scope_id),
                task_id: None,
                kind: "scheduler.round_report",
                category: "scheduler",
                message: &format!("轮次边界：{n} 个任务到达终态（合并报告）"),
                payload: Some(&json!({ "terminal": n })),
                dedupe_key: Some(&format!("round-report-{scope_id}-{}", cursor)),
            })?;
        }
        Ok(())
    }
}

/// worker 执行 / 核对期间续租，任务离开目标状态或换代后自动退出。
pub(super) fn spawn_lease_keeper(
    store: Arc<Store>,
    task_id: String,
    epoch: i64,
    statuses: &'static [&'static str],
    lease_ms: i64,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let every = (lease_ms / 3).clamp(500, 10_000) as u64;
        let mut ticker = tokio::time::interval(Duration::from_millis(every));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        ticker.tick().await;
        loop {
            ticker.tick().await;
            let now = chrono::Utc::now().timestamp_millis();
            match store.get_task(&task_id) {
                Ok(Some(t)) if t.epoch == epoch && statuses.contains(&t.status.as_str()) => {
                    store
                        .task_heartbeat(&task_id, now + lease_ms)
                        .ignore_with_log("任务心跳续约");
                }
                _ => break,
            }
        }
    })
}
