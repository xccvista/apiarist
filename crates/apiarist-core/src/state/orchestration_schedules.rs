//! Store 领域方法：orchestration。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

impl Store {
    /// 定时行的字段即 schedule 表列的 1:1 映射，聚合参数结构体会引入无意义的中间层。
    ///
    /// # Errors
    ///
    /// - `flow` / `name` / `cron` 去空白后为空；
    /// - `project_id` 不存在或项目已归档；
    /// - 落库失败。
    pub fn create_schedule(&self, schedule: ScheduleInput<'_>) -> Result<ScheduleRow> {
        let ScheduleInput {
            project_id,
            pack_id,
            flow,
            name,
            cron,
            output,
            next_run_at,
            notify_session,
        } = schedule;

        anyhow::ensure!(!flow.trim().is_empty(), "定时必须绑定行业包流程");
        anyhow::ensure!(!name.trim().is_empty(), "定时名称不能为空");
        anyhow::ensure!(!cron.trim().is_empty(), "cron 不能为空");
        let id = uuid::Uuid::new_v4().to_string();
        let now = now_ms();
        {
            let conn = self.conn();
            let exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM projects WHERE id = ?1",
                params![project_id],
                |r| r.get(0),
            )?;
            anyhow::ensure!(exists > 0, "项目不存在: {project_id}");
            // 归档项目停止新建定时（ADR 0014 D2）。
            let status: String = conn.query_row(
                "SELECT status FROM projects WHERE id = ?1",
                params![project_id],
                |r| r.get(0),
            )?;
            anyhow::ensure!(status != "archived", "项目已归档，不能新建定时");
            conn.execute(
                "INSERT INTO schedules(id, project_id, pack_rev, flow, name, cron, output,
                    enabled, next_run_at, notify_session, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, ?8, ?9, ?10, ?10)",
                params![
                    id,
                    project_id,
                    pack_id,
                    flow,
                    name,
                    cron,
                    output,
                    next_run_at,
                    notify_session,
                    now
                ],
            )?;
        }
        self.get_schedule(&id)?.context("定时写入后读不回")
    }

    pub fn get_schedule(&self, id: &str) -> Result<Option<ScheduleRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                &format!("{SCHEDULE_SELECT} WHERE id = ?1"),
                params![id],
                schedule_from_row,
            )
            .optional()?;
        Ok(row)
    }

    pub fn list_schedules(&self, project_id: Option<&str>) -> Result<Vec<ScheduleRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "{SCHEDULE_SELECT} WHERE (?1 IS NULL OR project_id = ?1)
             ORDER BY enabled DESC, next_run_at IS NULL, next_run_at ASC, created_at ASC"
        ))?;
        let rows = stmt
            .query_map(params![project_id], schedule_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 暂停 / 恢复：恢复时由调用方按 cron 重新计算 `next_run_at`（FR-ORCH-22）。
    pub fn set_schedule_enabled(
        &self,
        id: &str,
        enabled: bool,
        next_run_at: Option<i64>,
    ) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE schedules SET enabled = ?2, next_run_at = ?3, updated_at = ?4 WHERE id = ?1",
            params![id, if enabled { 1 } else { 0 }, next_run_at, now_ms()],
        )?;
        Ok(n > 0)
    }

    pub fn delete_schedule(&self, id: &str) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute("DELETE FROM schedules WHERE id = ?1", params![id])?;
        Ok(n > 0)
    }

    /// 到期的启用定时（暂停的不参与，FR-ORCH-22）。
    pub fn due_schedules(&self, now: i64) -> Result<Vec<ScheduleRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "{SCHEDULE_SELECT} WHERE enabled = 1 AND next_run_at IS NOT NULL AND next_run_at <= ?1
             ORDER BY next_run_at ASC"
        ))?;
        let rows = stmt
            .query_map(params![now], schedule_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 触发后推进下一次；`next_run_at = None` 表示暂时无法计算（保留但不再触发）。
    pub fn advance_schedule(&self, id: &str, next_run_at: Option<i64>) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "UPDATE schedules SET next_run_at = ?2, updated_at = ?3 WHERE id = ?1",
            params![id, next_run_at, now_ms()],
        )?;
        Ok(())
    }

    /// 编辑定时：名称 / 流程 / cron / 产出，并按新 cron 重算下一次。
    pub fn update_schedule(
        &self,
        id: &str,
        name: &str,
        flow: &str,
        cron: &str,
        output: Option<&str>,
        next_run_at: Option<i64>,
    ) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE schedules SET name = ?2, flow = ?3, cron = ?4, output = ?5,
                next_run_at = ?6, updated_at = ?7
             WHERE id = ?1",
            params![id, name, flow, cron, output, next_run_at, now_ms()],
        )?;
        Ok(n > 0)
    }

    // ---------- 编排：scopes ----------

    /// 建子任务：`kind` 声明执行方式（llm / command），command 子任务必须带命令文本。
    pub fn create_task(&self, inp: TaskInput<'_>) -> Result<TaskRow> {
        let TaskInput {
            scope_id,
            title,
            description,
            model,
            role,
            parent_session_id,
            kind,
            command,
        } = inp;
        anyhow::ensure!(!title.trim().is_empty(), "任务标题不能为空");
        let description = description.map(str::trim).filter(|d| !d.is_empty());
        anyhow::ensure!(
            matches!(kind, "llm" | "command"),
            "非法的任务执行方式: {kind}（仅支持 llm / command）"
        );
        let command = command.map(str::trim).filter(|c| !c.is_empty());
        anyhow::ensure!(
            kind != "command" || command.is_some(),
            "command 子任务必须提供 command 命令文本"
        );
        // 角色键只去空白不校验存在性：绑定缺失 / 模型名未知由 resolve_for 回落（台账 D5）。
        let role = role.map(str::trim).filter(|r| !r.is_empty());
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
            // 父会话回写通道只对会话创建的编排开放：UI/定时创建的编排挂了父会话会让
            // orchestrator::notify 把进度误发进无关会话（C4 配对约束）。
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
            let now = now_ms();
            // llm 子任务不落 command，避免脏数据被误派去执行。
            let command = if kind == "command" { command } else { None };
            conn.execute(
                "INSERT INTO tasks(id, scope_id, project_id, epoch, title, description, model,
                                   role, kind, command, status, parent_session_id,
                                   created_at, updated_at)
                 VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, ?7, ?8, ?9, 'pending', ?10, ?11, ?11)",
                params![
                    id,
                    scope_id,
                    project_id,
                    title.trim(),
                    description,
                    model,
                    role,
                    kind,
                    command,
                    parent_session_id,
                    now
                ],
            )?;
        }
        self.get_task(&id)?.context("任务写入后读不回")
    }

    pub fn get_task(&self, id: &str) -> Result<Option<TaskRow>> {
        let conn = self.conn();
        conn.query_row(
            &format!("{TASK_SELECT} WHERE id = ?1"),
            params![id],
            map_task_row,
        )
        .optional()
        .map_err(Into::into)
    }

    /// 混沌注入：把项目内未终态任务标记 failed（只作用当前项目）。
    pub fn fail_open_tasks(&self, project_id: &str) -> Result<usize> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET status = 'failed', verdict = 'failed', updated_at = ?2
             WHERE project_id = ?1 AND status IN ('pending','running','awaiting','verifying')",
            params![project_id, now_ms()],
        )?;
        Ok(n)
    }

    pub fn list_tasks(&self, project_id: &str, scope_id: Option<&str>) -> Result<Vec<TaskRow>> {
        let conn = self.conn();
        let (sql, args): (String, Vec<String>) = match scope_id {
            Some(sid) => (
                format!("{TASK_SELECT} WHERE scope_id = ?1 ORDER BY created_at ASC"),
                vec![sid.to_string()],
            ),
            None => (
                format!("{TASK_SELECT} WHERE project_id = ?1 ORDER BY created_at ASC"),
                vec![project_id.to_string()],
            ),
        };
        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt
            .query_map(rusqlite::params_from_iter(args.iter()), map_task_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// `pending → running`：设置租约与进度预算，并清除看门狗阶梯。
    pub fn start_task(&self, id: &str, lease_until: i64, budget_ms: i64) -> Result<bool> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE tasks SET status = 'running', watchdog = 'normal', lease_until = ?2,
                    budget_remaining_ms = ?3, updated_at = ?4
             WHERE id = ?1 AND status = 'pending'",
            params![id, lease_until, budget_ms, now_ms()],
        )?;
        Ok(n > 0)
    }
}
