//! 编排调度器：调度 tick 与单 scope 推进。

use crate::logging::LogErr;

use crate::state::{ScopeRow, TaskEventInput};
use anyhow::Result;
use serde_json::json;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use super::consts::{PROBE_MS, TICK_MS};
use super::policy::{budget_limits, is_terminal, required_verified};
use super::types::Orchestrator;

impl Orchestrator {
    pub(super) fn tick(self: &Arc<Self>) -> Result<()> {
        let now = chrono::Utc::now().timestamp_millis();
        for project in self.store.list_projects()? {
            let scopes = self.store.list_scopes(&project.id, false)?;
            for scope in scopes {
                self.tick_scope(&scope, now)?;
            }
        }
        self.coalesce(now)?;
        // C5 轮次边界报告合并：以「已通知水位」为游标聚合本轮终态任务。
        // 游标推进在 drain_parent_notifications 内完成（同一把尺子）。
        self.merge_round_boundaries(self.notify_cursor.load(Ordering::SeqCst).max(0))?;
        self.drain_outbox();
        // 父会话进度通知：扫新终态事件 → 写回创建编排的会话（幂等，失败只告警）。
        self.drain_parent_notifications();
        Ok(())
    }

    fn tick_scope(self: &Arc<Self>, scope: &ScopeRow, now: i64) -> Result<()> {
        if !matches!(scope.status.as_str(), "running" | "paused") {
            return Ok(());
        }
        let (lease_ms, budget_ms, window_ms) = budget_limits(scope);
        let paused = scope.status == "paused";
        let human = scope.control_mode == "human";
        let mut tasks = self.store.list_tasks(&scope.project_id, Some(&scope.id))?;

        // 1) harness：有 worker 时交给 LLM 语义核对；否则确定性规则裁定。
        for t in tasks.iter().filter(|t| t.status == "verifying") {
            if self.worker_available() {
                self.dispatch_verification(t.clone(), scope.clone());
            } else {
                self.verify_task(t);
            }
        }

        // 2) 双时钟：进度预算（仅 running）与租约阶梯。
        if !paused {
            for t in tasks.iter().filter(|t| t.status == "running") {
                if t.budget_remaining_ms.is_none() {
                    let _ = self.store.task_heartbeat(&t.id, now + lease_ms);
                    continue;
                }
                match self.store.tick_budget(&t.id, TICK_MS)? {
                    Some(left) if left <= 0 => {
                        self.emit(TaskEventInput {
                            project_id: &t.project_id,
                            scope_id: Some(&scope.id),
                            task_id: Some(&t.id),
                            kind: "task.probe",
                            category: "suspect",
                            message: "进度预算耗尽，阶梯升级",
                            payload: Some(&json!({ "budgetMs": budget_ms })),
                            dedupe_key: Some(&format!("budget-{}-{}", t.id, t.epoch)),
                        })
                        .ignore_with_log("编排事件补记");
                        if self.store.finish_task(&t.id, "cancelled", None)? {
                            // 置位取消句柄让执行中的 worker 循环立刻收尾。
                            // 只改库状态是不够的：循环感知不到，要跑满总预算才结束，
                            // 那段时间预算照烧、结果最后仍以 late_artifact 丢弃。
                            // 放在 finish_task 成功分支内——只有真把任务判成 cancelled
                            // 才去掐循环，避免给已终态任务发无效取消。
                            crate::worker::cancel_by_task(&t.id);
                            self.emit(TaskEventInput {
                                project_id: &t.project_id,
                                scope_id: Some(&scope.id),
                                task_id: Some(&t.id),
                                kind: "task.cancelled",
                                category: "terminal",
                                message: "进度预算耗尽，任务终止",
                                payload: None,
                                dedupe_key: Some(&format!("cancel-budget-{}-{}", t.id, t.epoch)),
                            })
                            .ignore_with_log("编排事件补记");
                        }
                    }
                    _ => {
                        let expired = t.lease_until.is_none_or(|l| l <= now);
                        if expired {
                            match t.watchdog.as_str() {
                                "normal" => {
                                    if self.store.escalate_watchdog(
                                        &t.id,
                                        "suspect",
                                        now + PROBE_MS,
                                    )? {
                                        self.emit(TaskEventInput {
                                            project_id: &t.project_id,
                                            scope_id: Some(&scope.id),
                                            task_id: Some(&t.id),
                                            kind: "task.suspect",
                                            category: "suspect",
                                            message: "租约到期，标记可疑并发出探针",
                                            payload: None,
                                            dedupe_key: Some(&format!(
                                                "suspect-{}-{}",
                                                t.id, t.epoch
                                            )),
                                        })
                                        .ignore_with_log("编排事件补记");
                                    }
                                }
                                "suspect" => {
                                    if self.store.escalate_watchdog(
                                        &t.id,
                                        "probe",
                                        now + PROBE_MS,
                                    )? {
                                        self.emit(TaskEventInput {
                                            project_id: &t.project_id,
                                            scope_id: Some(&scope.id),
                                            task_id: Some(&t.id),
                                            kind: "task.probe",
                                            category: "suspect",
                                            message: "探针无响应，继续观察",
                                            payload: None,
                                            dedupe_key: Some(&format!(
                                                "probe-{}-{}",
                                                t.id, t.epoch
                                            )),
                                        })
                                        .ignore_with_log("编排事件补记");
                                    }
                                }
                                _ => {
                                    if self.store.finish_task(&t.id, "cancelled", None)? {
                                        // 同上：租约到期且探针无响应时，执行中的循环也要
                                        // 立刻收尾，而不是等它自己跑满预算。
                                        crate::worker::cancel_by_task(&t.id);
                                        self.emit(TaskEventInput {
                                            project_id: &t.project_id,
                                            scope_id: Some(&scope.id),
                                            task_id: Some(&t.id),
                                            kind: "task.cancelled",
                                            category: "terminal",
                                            message: "租约到期且探针无响应，任务取消",
                                            payload: None,
                                            dedupe_key: Some(&format!(
                                                "cancel-lease-{}-{}",
                                                t.id, t.epoch
                                            )),
                                        })
                                        .ignore_with_log("编排事件补记");
                                    }
                                }
                            }
                        }
                    }
                }
            }
            // 等授权：预算挂起为 ∞，租约继续续期（FR-ORCH-09）。
            // awaiting_input 不走这里（D7）：不发心跳，updated_at 保持为进入时刻，
            // 作为超时放行锚点（scan_human_timeouts），且跨重启存活。
            for t in tasks.iter().filter(|t| t.status == "awaiting") {
                let _ = self.store.task_heartbeat(&t.id, now + lease_ms);
            }
        }

        // 3) 依赖门控 + 并发上限（D4）：先把死上游的传递不可达下游置 skipped（幂等，
        //    挂在候选挑选前，同 tick 内新 skipped 不占并发额度），再只启动
        //    「全部上游 verified」的 ready 任务，且不超过 concurrency。
        self.propagate_skipped(scope)?;
        tasks = self.store.list_tasks(&scope.project_id, Some(&scope.id))?;
        if !paused && !human {
            // D7：超时放行扫描（A3）——挂在候选挑选前；本轮新派生的节点下轮 tick 进 ready。
            self.scan_human_timeouts(scope, &tasks, now)?;
            let ready = self.ready_ids(scope, &tasks)?;
            let mut running = tasks.iter().filter(|t| t.status == "running").count() as i64;
            for t in tasks
                .iter()
                .filter(|t| t.status == "pending" && ready.contains(&t.id))
            {
                // D7：human 决策节点不占并发额度、不起 worker——直接进
                // awaiting_input + 问题卡冒泡（事件 / 收件箱 / 父会话）。
                if t.kind == "human" {
                    self.enter_awaiting_input(t, scope)?;
                    continue;
                }
                if running >= scope.concurrency {
                    break;
                }
                if self.store.start_task(&t.id, now + lease_ms, budget_ms)? {
                    running += 1;
                    self.emit(TaskEventInput {
                        project_id: &t.project_id,
                        scope_id: Some(&scope.id),
                        task_id: Some(&t.id),
                        kind: "task.started",
                        category: "control",
                        message: "任务开始执行",
                        payload: Some(&json!({ "leaseMs": lease_ms, "budgetMs": budget_ms })),
                        dedupe_key: Some(&format!("started-{}-{}", t.id, t.epoch)),
                    })
                    .ignore_with_log("编排事件补记");
                }
            }
        }

        // 3.5) 进程内 worker：每个 running 任务派发一次执行（含上一 tick 遗留）。
        // 这里不按 worker_available() 拦：command 子任务不依赖模型配置，
        // 可否执行由 dispatch_execution 内 can_execute(&task) 按任务判定。
        // human 决策节点正常不会进 running（3) 段已拦截置 awaiting_input），此处兜底防误派。
        if self.worker.is_some() && !human {
            tasks = self.store.list_tasks(&scope.project_id, Some(&scope.id))?;
            for t in tasks
                .iter()
                .filter(|t| t.status == "running" && t.kind != "human")
            {
                self.dispatch_execution(t.clone(), scope.clone());
            }
        }

        // 4) join：全部终态后按 join 语义收敛 Scope；参数只影响新调度，不回收已发任务。
        tasks = self.store.list_tasks(&scope.project_id, Some(&scope.id))?;
        if !tasks.is_empty() && tasks.iter().all(|t| is_terminal(&t.status)) {
            let verified = tasks.iter().filter(|t| t.status == "verified").count();
            let required = required_verified(scope, tasks.len());
            let (status, kind, message) = if verified >= required {
                (
                    "done",
                    "scope.done",
                    format!("任务全部终态，{verified}/{} 通过验证", tasks.len()),
                )
            } else {
                (
                    "failed",
                    "scope.failed",
                    format!(
                        "任务全部终态，仅 {verified}/{} 通过验证（阈值 {required}）",
                        tasks.len()
                    ),
                )
            };
            // D9：收敛与 wake_outbox **同事务**（converge_scope 内部完成，禁止先提交再插）。
            // 收件人只由创建期固化的 notify_session 决定，不判 source；为空 → 收件箱 + warn，
            // 不静默丢弃。唤醒投递由 endpoint 侧 relay 消费（本 tick 只落凭据）。
            if self
                .store
                .converge_scope(&scope.id, status, scope.notify_session.as_deref())?
            {
                self.emit(TaskEventInput {
                        project_id: &scope.project_id,
                        scope_id: Some(&scope.id),
                        task_id: None,
                        kind,
                        category: "terminal",
                        message: &message,
                        payload: Some(&json!({ "verified": verified, "total": tasks.len(), "required": required })),
                        dedupe_key: Some(&format!("scope-{}-{}", scope.id, status))}).ignore_with_log("编排事件补记");
                if scope.notify_session.is_none() {
                    self.record_no_recipient(scope, status);
                }
            }
        }
        let _ = window_ms;
        Ok(())
    }

    pub(super) fn worker_available(&self) -> bool {
        self.worker.as_ref().is_some_and(|w| w.available())
    }
}
