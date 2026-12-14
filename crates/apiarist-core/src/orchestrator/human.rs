//! 编排调度器：human 决策节点推进（台账 D7）。
//!
//! 两件事，都挂在 tick 上（不引入新唤醒通道）：
//! 1. [`Orchestrator::enter_awaiting_input`]——ready 的 human 节点置 `awaiting_input`
//!    并冒泡问题卡（事件 / 收件箱 / 父会话消息三路）。不占并发额度、不派 worker。
//! 2. [`Orchestrator::scan_human_timeouts`]——超时放行（A3）：配了
//!    `human_timeout_ms` + `default_choice` 到点走与作答同一套派生事务
//!    （reason="timeout"）；未配则继续等，不判 failed、scope 不收敛（有意）。
//!
//! 取消 / 暂停的退场收口在 dispatch 层（scope pause / takeover →
//! `Store::cancel_awaiting_input_tasks` + 问题卡退场事件），不在本模块。
//!
//! `awaiting_input` 不发心跳：`updated_at` = 进入时刻，即超时锚点，跨重启存活。

use crate::logging::LogErr;
use crate::orchestrator::human_ask;
use crate::state::{InboxItemInput, MessageInput, ScopeRow, TaskEventInput, TaskRow};
use anyhow::Result;
use serde_json::json;

use super::types::Orchestrator;

impl Orchestrator {
    /// ready 决策节点 → `awaiting_input` + 问题卡冒泡。幂等：非 pending 置入失败即返回。
    /// 状态迁移先行提交；三路冒泡（事件 / 收件箱 / 父会话）都可容忍失败
    /// （`ignore_with_log`）——冒泡是呈现层补偿，不让它打断调度。
    pub(super) fn enter_awaiting_input(&self, t: &TaskRow, scope: &ScopeRow) -> Result<()> {
        if !self.store.set_task_awaiting_input(&t.id)? {
            return Ok(());
        }
        let ask = t.ask.clone().unwrap_or_else(|| json!({}));
        self.emit(TaskEventInput {
            project_id: &t.project_id,
            scope_id: Some(&scope.id),
            task_id: Some(&t.id),
            kind: "task.awaiting_input",
            category: "control",
            message: "决策节点等待用户输入",
            payload: Some(&ask),
            dedupe_key: Some(&format!("ask-{}-{}", t.id, t.epoch)),
        })
        .ignore_with_log("编排事件补记");

        let question = human_ask::question_of(&ask);
        let options = human_ask::options_of(&ask);
        // 收件箱冒泡（与审批卡同一条通路）：payload 带作答入口信息，可直接跳决策节点。
        let payload = json!({
            "action": "orchestration.ask",
            "scopeId": scope.id,
            "taskId": t.id,
            "question": question,
            "options": options,
            "multi": human_ask::multi_of(&ask),
        });
        let reason = if question.trim().is_empty() {
            "编排决策节点等待用户作答"
        } else {
            question
        };
        self.store
            .create_inbox_item(InboxItemInput {
                project_id: &t.project_id,
                session_id: t.parent_session_id.as_deref(),
                kind: "blocked",
                title: &format!("编排决策：{}", t.title),
                reason: Some(reason),
                risk: "medium",
                payload: Some(&payload),
                source: Some("orchestration.ask"),
            })
            .ignore_with_log("收件箱问题卡写入");

        // 父会话问题卡（与进度通知同通路）：用户在线程里看到，模型下一轮读到。
        if let Some(parent) = t.parent_session_id.as_deref() {
            let content = format!(
                "[编排决策]「{}」的决策节点「{}」待你作答：{}\n选项：{}\n请在编排页作答；作答后会在决策节点下游自动派生后续节点。",
                scope.name,
                t.title,
                question,
                options.join(" / ")
            );
            self.store
                .add_message_typed(MessageInput {
                    session_id: parent,
                    role: "assistant",
                    content: &content,
                    usage: None,
                    reasoning: None,
                    tool_json: None,
                    kind: "system",
                    dedup_key: Some(&format!("orch-ask-{}", t.id)),
                })
                .ignore_with_log("父会话问题卡写入");
        }
        Ok(())
    }

    /// 超时放行扫描（A3）：只对配了 `human_timeout_ms` + `default_choice` 的节点动作。
    /// 派生失败（如超 max_tasks）只落一次 dedupe 事件、保持 `awaiting_input`，
    /// 下一 tick 重试——瞬时故障自愈，持久故障在控制日志可见。
    pub(super) fn scan_human_timeouts(
        &self,
        scope: &ScopeRow,
        tasks: &[TaskRow],
        now: i64,
    ) -> Result<()> {
        for t in tasks
            .iter()
            .filter(|t| t.status == "awaiting_input" && t.kind == "human")
        {
            let Some(ask) = t.ask.as_ref() else {
                continue;
            };
            let Some(timeout_ms) = human_ask::timeout_ms_of(ask) else {
                continue;
            };
            let Some(default) = human_ask::default_choice_of(ask) else {
                continue;
            };
            if t.updated_at.saturating_add(timeout_ms) > now {
                continue;
            }
            match self.store.answer_human_task(
                &t.id,
                std::slice::from_ref(&default),
                None,
                "timeout",
            ) {
                Ok(out) => {
                    self.emit(TaskEventInput {
                        project_id: &out.project_id,
                        scope_id: Some(&out.scope_id),
                        task_id: Some(&out.decision_task_id),
                        kind: "dag.derived",
                        category: "control",
                        message: &format!(
                            "决策节点超时放行（默认选项「{}」），派生 {} 个后续节点",
                            default,
                            out.task_ids.len()
                        ),
                        payload: Some(&out.payload()),
                        dedupe_key: Some(&format!("derived-{}-timeout", out.decision_task_id)),
                    })
                    .ignore_with_log("编排事件补记");
                }
                Err(e) => {
                    self.emit(TaskEventInput {
                        project_id: &t.project_id,
                        scope_id: Some(&scope.id),
                        task_id: Some(&t.id),
                        kind: "task.derive_blocked",
                        category: "suspect",
                        message: &format!("决策节点超时放行失败，保持等待：{e}"),
                        payload: None,
                        dedupe_key: Some(&format!("timeout-fail-{}", t.id)),
                    })
                    .ignore_with_log("编排事件补记");
                }
            }
        }
        Ok(())
    }
}
