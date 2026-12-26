//! 父会话进度通知：编排子任务到终态 / 编排收敛时，把进度写回创建编排的会话。
//!
//! 模型按「一次用户消息一轮」运行，没有可被回调的常驻进程。所以「通知派发任务的模型」
//! 与审批卡 / plan 卡同路：内核把进度消息写进 `parent_session_id` 指向的会话，用户在线程里
//! 实时看到，模型在下一轮读到（`build_messages` 按 role 收录，system 卡同样进上下文）；
//! `orch_status` 工具则让模型随时主动查询。
//!
//! 触发条件：某 scope 出现新的 `category="terminal"` 事件（task.verified/failed/cancelled、
//! scope.done/failed），或出现 `task.verify_stalled`（核对重试耗尽挂起，ADR 0041 D3）。
//! 由调度 tick 驱动，用全局游标 `notify_cursor` 只看新事件；**首跑建立基线、
//! 不回补逐事件历史**——逐事件回补会造成通知风暴。消息幂等由 `dedup_key`（scope + 最大 seq）保证。
//!
//! 例外（v26）：基线之前已终态但父会话从未收到过通知的 scope（内核停摆期间积压），
//! 每个补**一条**聚合通知（`catch_up_missed_notifications`）——量级 = scope 数，
//! 不构成风暴，但消除「模型不知道任务已完成」的盲区。

use super::types::Orchestrator;
use crate::logging::LogErr;
use crate::state::MessageInput;
use anyhow::Result;
use std::collections::HashMap;
use std::sync::atomic::Ordering;

impl Orchestrator {
    /// 排空游标之后的新终态事件 → 父会话通知。每 tick 调一次；失败只告警，不打断调度。
    pub(super) fn drain_parent_notifications(&self) {
        let cursor = self.notify_cursor.load(Ordering::SeqCst);
        // 首跑（cursor=-1）：用当前最大 seq 建基线，不回补历史事件（防通知风暴）。
        // 但基线之前「已终态、父会话却没收到过通知」的 scope 是内核停摆期间积压的，
        // 对模型是盲区——每个补**一条**聚合通知（v26），量级 = scope 数，不构成风暴。
        if cursor < 0 {
            let baseline = self.store.max_task_event_seq().unwrap_or(0);
            self.notify_cursor.store(baseline, Ordering::SeqCst);
            self.catch_up_missed_notifications();
            return;
        }
        let events = match self.store.task_events_between(cursor, i64::MAX) {
            Ok(e) => e,
            Err(e) => {
                log::warn!("父会话通知扫描失败: {e}");
                return;
            }
        };
        let max_seq = events.last().map(|e| e.seq).unwrap_or(cursor);
        // 终态事件按 (project, scope) 聚合，取每个 scope 的最大 seq。
        let mut by_scope: HashMap<(String, String), i64> = HashMap::new();
        for e in events.iter().filter(|e| e.category == "terminal") {
            if let Some(sid) = &e.scope_id {
                let key = (e.project_id.clone(), sid.clone());
                by_scope
                    .entry(key)
                    .and_modify(|m| *m = (*m).max(e.seq))
                    .or_insert(e.seq);
            }
        }
        for ((project_id, scope_id), max_event_seq) in by_scope {
            if let Err(e) = self.notify_scope_progress(&project_id, &scope_id, max_event_seq, None)
            {
                log::warn!("父会话进度通知写入失败（scope={scope_id}）: {e}");
            }
        }
        // ADR 0041 D3：核对挂起是 control 事件，不在 terminal 聚合里，必须单独通知父会话。
        let mut stalled_by_scope: HashMap<(String, String), (i64, Vec<String>)> = HashMap::new();
        for e in events.iter().filter(|e| e.kind == "task.verify_stalled") {
            if let (Some(sid), Some(tid)) = (&e.scope_id, &e.task_id) {
                let entry = stalled_by_scope
                    .entry((e.project_id.clone(), sid.clone()))
                    .or_insert((e.seq, Vec::new()));
                entry.0 = entry.0.max(e.seq);
                if !entry.1.contains(tid) {
                    entry.1.push(tid.clone());
                }
            }
        }
        for ((project_id, scope_id), (max_event_seq, task_ids)) in stalled_by_scope {
            if let Err(e) =
                self.notify_verify_stalled(&project_id, &scope_id, &task_ids, max_event_seq)
            {
                log::warn!("核对挂起父会话通知写入失败（scope={scope_id}）: {e}");
            }
        }
        // 游标推进到本次见到的最大 seq（含非终态事件，避免下轮重复拉取）。
        self.notify_cursor.store(max_seq, Ordering::SeqCst);
    }

    /// 给 scope 的父会话写一条进度通知（dedup_key 幂等）。
    ///
    /// scope 读不回、或没有父会话（UI / CLI 创建的编排）时静默跳过——通知只服务模型创建的编排。
    /// `dedup_override` 给重启补投用（固定键）；None = 常规路径（seq 键）。
    fn notify_scope_progress(
        &self,
        project_id: &str,
        scope_id: &str,
        max_event_seq: i64,
        dedup_override: Option<&str>,
    ) -> Result<()> {
        let Some(scope) = self.store.get_scope(scope_id)? else {
            return Ok(());
        };
        let tasks = self.store.list_tasks(project_id, Some(scope_id))?;
        let Some(parent) = tasks
            .iter()
            .filter_map(|t| t.parent_session_id.as_deref())
            .next()
        else {
            return Ok(());
        };
        let total = tasks.len();
        let verified = tasks.iter().filter(|t| t.status == "verified").count();
        let failed = tasks.iter().filter(|t| t.status == "failed").count();
        // DAG 口径（D4）：skipped = 上游失败传递不可达；pending = 还在等依赖/额度的。
        let skipped = tasks.iter().filter(|t| t.status == "skipped").count();
        let pending = tasks.iter().filter(|t| t.status == "pending").count();
        let converged = matches!(
            scope.status.as_str(),
            "done" | "failed" | "stopped" | "deleted"
        );
        let summary = if converged {
            format!(
                "[编排进度]「{}」已收敛（{}）：验证通过 {verified} / 失败 {failed} / 跳过 {skipped} / 共 {total}。",
                scope.name, scope.status
            )
        } else {
            format!(
                "[编排进度]「{}」：验证通过 {verified} / 失败 {failed} / 待启动 {pending} / 跳过 {skipped} / 共 {total}。",
                scope.name
            )
        };
        let mut summary = summary;
        let terminal_tasks: Vec<_> = tasks
            .iter()
            .filter(|t| {
                matches!(
                    t.status.as_str(),
                    "verified" | "failed" | "cancelled" | "skipped"
                )
            })
            .collect();
        if !terminal_tasks.is_empty() {
            for t in terminal_tasks.iter().take(3) {
                let title = t.title.replace(['\n', '|'], " ");
                summary.push_str(&format!("\n· {}：{}", title, status_zh(&t.status)));
            }
            if terminal_tasks.len() > 3 {
                summary.push_str(&format!(
                    "\n· 另有 {} 项终态未列出",
                    terminal_tasks.len() - 3
                ));
            }
        }
        let dedup = dedup_override
            .map(String::from)
            .unwrap_or_else(|| format!("orch-notify-{scope_id}-{max_event_seq}"));
        self.store
            .add_message_typed(MessageInput {
                session_id: parent,
                role: "assistant",
                content: &summary,
                usage: None,
                reasoning: None,
                tool_json: None,
                kind: "system",
                dedup_key: Some(&dedup),
            })
            .ignore_with_log("父会话进度通知写入");
        Ok(())
    }

    /// 给 scope 的父会话写一条核对挂起通知（只针对当前仍 `verifying` 的挂起任务，已裁决的不打扰）。
    fn notify_verify_stalled(
        &self,
        project_id: &str,
        scope_id: &str,
        task_ids: &[String],
        max_event_seq: i64,
    ) -> Result<()> {
        let Some(scope) = self.store.get_scope(scope_id)? else {
            return Ok(());
        };
        let tasks = self.store.list_tasks(project_id, Some(scope_id))?;
        let Some(parent) = tasks
            .iter()
            .filter_map(|t| t.parent_session_id.as_deref())
            .next()
        else {
            return Ok(());
        };
        let stuck: Vec<_> = tasks
            .iter()
            .filter(|t| t.status == "verifying" && task_ids.iter().any(|id| id == &t.id))
            .collect();
        if stuck.is_empty() {
            return Ok(());
        }
        let mut content = format!(
            "[编排核对挂起]「{}」：{} 项任务多次核对未得出可靠结论（结果不确定或核对端点异常），已暂停自动重试并保持核对中，未自动放行。\
请检查核对端点后人工裁决：调用 orchestration/task/verdict 传 verdict=verified 或 failed（判 failed 后可再 retry_task 重开）。",
            scope.name,
            stuck.len()
        );
        for t in stuck.iter().take(3) {
            let title = t.title.replace(['\n', '|'], " ");
            content.push_str(&format!("\n· {title}：核对挂起中"));
        }
        if stuck.len() > 3 {
            content.push_str(&format!("\n· 另有 {} 项挂起未列出", stuck.len() - 3));
        }
        self.store
            .add_message_typed(MessageInput {
                session_id: parent,
                role: "assistant",
                content: &content,
                usage: None,
                reasoning: None,
                tool_json: None,
                kind: "system",
                dedup_key: Some(&format!("orch-verify-stalled-{scope_id}-{max_event_seq}")),
            })
            .ignore_with_log("核对挂起父会话通知写入");
        Ok(())
    }
}

mod restart;

/// 通知明细用的中文状态；表外值兜底为其它，与视图 orch_labels.rs::task_status_label 同口径
pub(crate) fn status_zh(status: &str) -> &'static str {
    match status {
        "verified" => "已验证",
        "failed" => "已失败",
        "cancelled" => "已取消",
        "skipped" => "已跳过",
        _ => "其它",
    }
}

#[cfg(test)]
mod stall_tests;
#[cfg(test)]
mod tests;
