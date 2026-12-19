//! Store 领域方法：编排 human 决策节点——创建 / 进入等待 / 暂停退场（台账 D7）。
//!
//! DDL 全部归 v24 迁移（kind / status CHECK 扩值 + `ask_json` 列），本模块零迁移。
//! ask 契约校验在 `orchestrator::human_ask`（纯函数）；作答派生与检环在
//! `orchestration_human_answer`（append-only 事务）。

use super::*;
use crate::orchestrator::human_ask;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};
use serde_json::Value;

/// 防误用（A3）：单 scope 的 human 决策节点上限。
const MAX_HUMAN_TASKS: i64 = 2;

impl Store {
    /// 建 human 决策节点（D7）：kind='human' + ask_json 创建期定稿（B4）。
    /// scope 状态 / 父会话来源校验与 `create_task` 同口径；另查单 scope human ≤ 2（A3）。
    ///
    /// 兼容入口：不收显式 model（按 None 落库）；需要透传 tasks[].model 的创建面
    /// （RPC `orchestration/scope/create`、`orch_create` 工具）走
    /// [`create_human_task_with_model`]。
    pub fn create_human_task(
        &self,
        scope_id: &str,
        title: &str,
        parent_session_id: Option<&str>,
        ask: &Value,
    ) -> Result<TaskRow> {
        self.create_human_task_with_model(scope_id, title, None, parent_session_id, ask)
    }

    /// 建 human 决策节点并落显式 model（D7）：校验与行为与 [`create_human_task`]
    /// 完全一致（title trim / validate_ask / max_tasks / MAX_HUMAN_TASKS /
    /// 父会话来源校验），仅 INSERT 时多写 model 列（tasks[].model 透传）。
    pub fn create_human_task_with_model(
        &self,
        scope_id: &str,
        title: &str,
        model: Option<&str>,
        parent_session_id: Option<&str>,
        ask: &Value,
    ) -> Result<TaskRow> {
        anyhow::ensure!(!title.trim().is_empty(), "任务标题不能为空");
        human_ask::validate_ask(ask)?;
        let id = uuid::Uuid::new_v4().to_string();
        {
            let conn = self.conn();
            let scope: Option<(String, i64, String, String)> = conn
                .query_row(
                    "SELECT project_id, max_tasks, status, source FROM scopes WHERE id = ?1",
                    params![scope_id],
                    |r| Ok((r.get(0)?, r.get::<_, i64>(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            let (project_id, max_tasks, status, source) =
                scope.context(format!("编排不存在: {scope_id}"))?;
            anyhow::ensure!(
                matches!(status.as_str(), "running" | "paused"),
                "编排已停止或结束，不能追加任务"
            );
            anyhow::ensure!(
                parent_session_id.is_none() || source == "session",
                "只有会话创建的编排才能挂父会话；当前编排来源：{source}"
            );
            let n: i64 = conn.query_row(
                "SELECT COUNT(*) FROM tasks WHERE scope_id = ?1",
                params![scope_id],
                |r| r.get(0),
            )?;
            anyhow::ensure!(n < max_tasks, "任务数已达上限 {max_tasks}");
            let humans: i64 = conn.query_row(
                "SELECT COUNT(*) FROM tasks WHERE scope_id = ?1 AND kind = 'human'",
                params![scope_id],
                |r| r.get(0),
            )?;
            anyhow::ensure!(
                humans < MAX_HUMAN_TASKS,
                "单个编排最多 {MAX_HUMAN_TASKS} 个 human 决策节点（防误用，台账 A3）"
            );
            let now = now_ms();
            conn.execute(
                "INSERT INTO tasks(id, scope_id, project_id, epoch, title, model, kind, status,
                                   ask_json, parent_session_id, created_at, updated_at)
                  VALUES (?1, ?2, ?3, 1, ?4, ?5, 'human', 'pending', ?6, ?7, ?8, ?8)",
                params![
                    id,
                    scope_id,
                    project_id,
                    title.trim(),
                    model,
                    ask.to_string(),
                    parent_session_id,
                    now
                ],
            )?;
        }
        self.get_task(&id)?.context("任务写入后读不回")
    }

    /// `pending → awaiting_input`（D7）：决策节点到 ready 后不派 worker、不占并发额度，
    /// 等用户作答。不发心跳：`updated_at` = 进入时刻，即超时放行（A3）的锚点，
    /// 天然跨重启存活（对标 LangGraph interrupt 的持久化问题卡）。
    pub fn set_task_awaiting_input(&self, id: &str) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET status = 'awaiting_input', lease_until = NULL,
                    budget_remaining_ms = NULL, updated_at = ?2
             WHERE id = ?1 AND status = 'pending'",
            params![id, now_ms()],
        )?;
        Ok(n > 0)
    }

    /// 暂停收口（A3 / D7 操作 6）：等输入的决策节点不随暂停存活——转 `cancelled`
    /// 并返回被转的 id，由调用方补「问题卡退场」terminal 事件。
    /// stop 路径不走这里（`finish_task` 的 WHERE 本就覆盖 awaiting_input）。
    pub fn cancel_awaiting_input_tasks(&self, scope_id: &str) -> Result<Vec<String>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        // stmt 与游标临时值的借期必须在 commit 前结束：rows 落局部变量，先于 stmt 析构。
        let ids: Vec<String> = {
            let mut stmt = tx.prepare(
                "SELECT id FROM tasks WHERE scope_id = ?1 AND status = 'awaiting_input'
             ORDER BY created_at, rowid",
            )?;
            let rows = stmt
                .query_map(params![scope_id], |r| r.get(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            rows
        };
        let now = now_ms();
        for id in &ids {
            tx.execute(
                "UPDATE tasks SET status = 'cancelled', lease_until = NULL,
                        budget_remaining_ms = NULL, updated_at = ?2
                 WHERE id = ?1 AND status = 'awaiting_input'",
                params![id, now],
            )?;
        }
        tx.commit()?;
        Ok(ids)
    }
}
