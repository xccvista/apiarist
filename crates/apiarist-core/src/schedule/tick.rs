//! schedule：自动 tick 循环。

use crate::logging::LogErr;

use crate::audit::{self, AuditEvent};
use crate::state::{Store, TaskEventInput};
use anyhow::Result;
use serde::Serialize;
use serde_json::json;

use super::*;

#[derive(Debug, Clone, Serialize)]
pub struct TickTrigger {
    pub schedule_id: String,
    pub name: String,
    pub scope_id: String,
    pub task_id: String,
    pub next_run_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct TickReport {
    pub due: usize,
    pub triggered: Vec<TickTrigger>,
    pub errors: Vec<String>,
}

/// 处理到期定时（显式驱动；暂停的不会被选中）。
pub fn tick(store: &Store, now: i64) -> Result<TickReport> {
    let due = store.due_schedules(now)?;
    let mut report = TickReport {
        due: due.len(),
        ..Default::default()
    };
    for row in due {
        let next = next_run(&row.cron, now).ok().flatten();
        let occurrence = row.next_run_at.unwrap_or(now);
        match launch_scope(store, &row) {
            Ok((scope_id, task_id, used_rev)) => {
                if let Err(e) = store.advance_schedule(&row.id, next) {
                    report
                        .errors
                        .push(format!("{}: 推进下一次失败: {e}", row.id));
                }
                let mut ev = AuditEvent::new(None, "schedule.fire");
                ev.detail = Some(json!({
                    "schedule_id": row.id,
                    "project_id": row.project_id,
                    "scope_id": scope_id.clone(),
                    "task_id": task_id.clone(),
                    "fixed_rev": row.pack_rev,
                    "used_rev": used_rev,
                    "next_run_at": next,
                }));
                audit::record(store, ev);
                // 写入编排事件日志，让视图的「事件」区能看到定时触发（15 §7.1）。
                store
                    .append_task_event(TaskEventInput {
                        project_id: &row.project_id,
                        scope_id: Some(&scope_id),
                        task_id: Some(&task_id),
                        kind: "scheduler.fire",
                        category: "scheduler",
                        message: &format!("定时触发：{}", row.name),
                        payload: Some(&json!({
                            "scheduleId": row.id,
                            "flow": row.flow,
                            "packRev": used_rev,
                            "usedRev": used_rev,
                            "fixedRev": row.pack_rev,
                            "nextRunAt": next,
                        })),
                        dedupe_key: Some(&format!("schedule-fire-{}-{}", row.id, occurrence)),
                    })
                    .ignore_with_log("任务事件补记");
                report.triggered.push(TickTrigger {
                    schedule_id: row.id,
                    name: row.name,
                    scope_id,
                    task_id,
                    next_run_at: next,
                });
            }
            Err(e) => {
                // 失败也推进下一次，避免每个 tick 重复撞同一个坏作业。
                store
                    .advance_schedule(&row.id, next)
                    .ignore_with_log("排期推进落库");
                let mut ev = AuditEvent::new(None, "schedule.fire_failed");
                ev.detail = Some(json!({
                    "schedule_id": row.id,
                    "project_id": row.project_id,
                    "error": e.to_string(),
                    "next_run_at": next,
                }));
                audit::record(store, ev);
                store
                    .append_task_event(TaskEventInput {
                        project_id: &row.project_id,
                        scope_id: None,
                        task_id: None,
                        kind: "scheduler.fire_failed",
                        category: "scheduler",
                        message: &format!("定时触发失败：{}", row.name),
                        payload: Some(&json!({ "scheduleId": row.id, "error": e.to_string() })),
                        dedupe_key: Some(&format!(
                            "schedule-fire-failed-{}-{}",
                            row.id, occurrence
                        )),
                    })
                    .ignore_with_log("任务事件补记");
                report.errors.push(format!("{}: 发起编排失败: {e}", row.id));
            }
        }
    }
    Ok(report)
}

/// 自动 tick 循环：进程内单实例，随内核停机信号退出。
///
/// 间隔由 `APIARIST_SCHEDULE_TICK_MS`（毫秒，验收用）或
/// `APIARIST_SCHEDULE_TICK_SECS`（秒，默认 30）决定；首轮立即检查一次。
pub fn spawn_loop(
    store: std::sync::Arc<Store>,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
    interval: std::time::Duration,
) {
    log::info!("定时循环已启动（每 {} ms 检查一次）", interval.as_millis());
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                changed = shutdown.changed() => {
                    if changed.is_err() || *shutdown.borrow() {
                        break;
                    }
                }
                _ = ticker.tick() => {}
            }
            if *shutdown.borrow() {
                break;
            }
            match tick(&store, now_ms()) {
                Ok(report) if report.due > 0 => {
                    log::info!(
                        "定时 tick：到期 {} · 触发 {} · 错误 {}",
                        report.due,
                        report.triggered.len(),
                        report.errors.len()
                    );
                    for item in &report.triggered {
                        log::info!(
                            "  {} → scope {} / task {}（下一次 {}）",
                            item.name,
                            item.scope_id,
                            item.task_id,
                            item.next_run_at
                                .map(|n| n.to_string())
                                .unwrap_or_else(|| "—".into())
                        );
                    }
                    for e in &report.errors {
                        log::info!("  错误: {e}");
                    }
                }
                Ok(_) => {}
                Err(e) => log::warn!("定时 tick 失败: {e}"),
            }
        }
    });
}

/// 读取 tick 间隔：毫秒变量优先，其次秒变量，最后 30s。
pub fn interval_from_env() -> std::time::Duration {
    if let Ok(raw) = std::env::var("APIARIST_SCHEDULE_TICK_MS") {
        if let Ok(ms) = raw.trim().parse::<u64>() {
            return std::time::Duration::from_millis(ms.clamp(50, 3_600_000));
        }
    }
    let secs = std::env::var("APIARIST_SCHEDULE_TICK_SECS")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(30);
    std::time::Duration::from_secs(secs.clamp(1, 3600))
}

pub(crate) fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
