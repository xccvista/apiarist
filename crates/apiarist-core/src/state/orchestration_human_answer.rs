//! Store 领域方法：human 决策节点的作答派生（台账 D7 核心，B5 / B7 / B8 / 操作 5）。
//!
//! 单事务 append-only：INSERT 所选分支任务、补 `task_deps` 边（上游 = 决策节点），
//! 并 UPDATE 决策节点自身（答案 claim + verified）；事务内零 DELETE、零其它 task 行 UPDATE。
//! 校验在内核（B5，GUI 只渲染不猜）：ask 契约在 `orchestrator::human_ask`（纯函数），
//! 检环复用 `orchestrator::dag::find_cycle`（纯函数、零依赖）——同属 apiarist-core，非跨层反向依赖。

use super::*;
use crate::orchestrator::{dag, human_ask};
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension, Transaction};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;

/// human 决策节点作答 / 超时放行的返回值（台账 D7）：供调用方补记 `dag.derived` 事件与回执。
///
/// 定义放在这里而不是 `types_core`：唯一生产者是下面的 `answer_human_task`，
/// 类型与它的产出同处一文件，读作答派生时不必跳到行类型集合里找。
#[derive(Debug, Clone, Serialize)]
pub struct HumanAnswerOutcome {
    pub project_id: String,
    pub scope_id: String,
    pub decision_task_id: String,
    /// 用户所选选项（单选 1 项；多选按选择顺序去重）。
    pub choice: Vec<String>,
    pub note: Option<String>,
    /// 所选分支新物化出的下游任务 id（按模板顺序）。
    pub task_ids: Vec<String>,
    /// "answer" = 用户作答；"timeout" = default_choice 超时放行（A3）。
    pub reason: String,
}

impl HumanAnswerOutcome {
    /// `dag.derived` 事件 payload（台账 A2 审计契约，字段名以台账为准）。
    pub fn payload(&self) -> serde_json::Value {
        serde_json::json!({
            "decision_task_id": self.decision_task_id,
            "choice": self.choice,
            "note": self.note,
            "task_ids": self.task_ids,
            "reason": self.reason,
        })
    }
}

impl Store {
    /// 作答并派生（RPC `orchestration/task/answer` 与超时放行共用）：
    ///
    /// 校验（B5）：仅 `awaiting_input` 可答、仅 human；choices ⊆ options；单选恰 1、
    /// 多选至少 1；note 只落库不参与路由。选项无预设分支时：仅当尚未收集到任何分支
    /// 任务且配了 default_choice（有分支）才按默认分支放行，否则拒绝（B5 文案）。
    /// 派生节点计入 `scope.max_tasks`，超限拒绝（B7）；派生后检环，成环保留原图。
    pub fn answer_human_task(
        &self,
        task_id: &str,
        choices: &[String],
        note: Option<&str>,
        reason: &str,
    ) -> Result<HumanAnswerOutcome> {
        anyhow::ensure!(
            matches!(reason, "answer" | "timeout"),
            "非法的派生原因: {reason}（仅 answer / timeout）"
        );
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        // 1) 读决策节点：派生任务继承 parent_session_id，父会话进度通知不断链。
        let (scope_id, project_id, kind, status, ask_json, parent): (
            String,
            String,
            String,
            String,
            Option<String>,
            Option<String>,
        ) = tx
            .query_row(
                "SELECT scope_id, project_id, kind, status, ask_json, parent_session_id
                 FROM tasks WHERE id = ?1",
                params![task_id],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get(5)?,
                    ))
                },
            )
            .optional()?
            .context(format!("任务不存在: {task_id}"))?;
        anyhow::ensure!(
            kind == "human",
            "只有 human 决策节点能作答（该任务 kind={kind}）"
        );
        anyhow::ensure!(
            status == "awaiting_input",
            "只有等待用户输入的决策节点能作答（当前状态: {status}）"
        );
        let ask: Value =
            serde_json::from_str(&ask_json.context("决策节点缺少 ask_json（创建期应写入）")?)
                .context("决策节点 ask_json 损坏")?;

        // 2) B5 作答校验。
        anyhow::ensure!(!choices.is_empty(), "请至少选择一个选项");
        anyhow::ensure!(
            human_ask::multi_of(&ask) || choices.len() == 1,
            "单选题只能选择一个选项（当前选了 {} 个）",
            choices.len()
        );
        let options = human_ask::options_of(&ask);
        let unknown: Vec<&str> = choices
            .iter()
            .map(|c| c.as_str())
            .filter(|c| !options.iter().any(|o| o == c))
            .collect();
        anyhow::ensure!(
            unknown.is_empty(),
            "选项不在问题里：{}。请重新选择",
            unknown.join("、")
        );
        let mut chosen: Vec<String> = Vec::new();
        for c in choices {
            if !chosen.contains(c) {
                chosen.push(c.clone());
            }
        }

        // 3) 分支解析：按选择顺序物化模板；无分支选项回落 default_choice，否则按 B5 拒绝。
        let mut templates: Vec<human_ask::BranchTask> = Vec::new();
        let mut missing: Vec<String> = Vec::new();
        for c in &chosen {
            match human_ask::branch_of(&ask, c) {
                Some(arr) => templates.extend(human_ask::parse_branch_tasks(arr, c)?),
                None => missing.push(c.clone()),
            }
        }
        if !missing.is_empty() {
            let mut fell_back = false;
            if templates.is_empty() {
                if let Some(d) = human_ask::default_choice_of(&ask) {
                    if let Some(arr) = human_ask::branch_of(&ask, &d) {
                        templates.extend(human_ask::parse_branch_tasks(arr, &d)?);
                        fell_back = true;
                    }
                }
            }
            anyhow::ensure!(
                fell_back,
                "选项「{}」没有预设后续任务，请改选，或在路线 (b) 下由模型派生",
                missing.join("、")
            );
        }

        // 4) B7 上限：派生节点计入 scope.max_tasks；写入前检查，超限零写入。
        let max_tasks: i64 = tx.query_row(
            "SELECT max_tasks FROM scopes WHERE id = ?1",
            params![scope_id],
            |r| r.get(0),
        )?;
        let current: i64 = tx.query_row(
            "SELECT COUNT(*) FROM tasks WHERE scope_id = ?1",
            params![scope_id],
            |r| r.get(0),
        )?;
        anyhow::ensure!(
            current + templates.len() as i64 <= max_tasks,
            "派生 {} 个后续节点将超出编排上限 {max_tasks}（现有 {current}），本次派生已回滚",
            templates.len()
        );

        // 5) 物化所选分支：只 INSERT 新任务行（append-only）。
        let now = now_ms();
        let mut new_ids: Vec<String> = Vec::with_capacity(templates.len());
        for t in &templates {
            let id = uuid::Uuid::new_v4().to_string();
            tx.execute(
                "INSERT INTO tasks(id, scope_id, project_id, epoch, title, model, kind, command,
                                   status, parent_session_id, created_at, updated_at)
                 VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, ?7, 'pending', ?8, ?9, ?9)",
                params![id, scope_id, project_id, t.title, t.model, t.kind, t.command, parent, now],
            )?;
            new_ids.push(id);
        }
        // 6) 依赖边：上游 = 决策节点（溯源由 task_deps 承载，A2——不引入 dag_epoch 列）。
        for id in &new_ids {
            tx.execute(
                "INSERT OR IGNORE INTO task_deps(scope_id, task_id, depends_on)
                 VALUES (?1, ?2, ?3)",
                params![scope_id, id, task_id],
            )?;
        }
        // 7) 检环（不变式兜底）：新节点只有入边，派生本身构不成环；既有图被投毒时
        //    在此拒绝——事务未提交即回滚，保持原图。
        ensure_graph_acyclic(&tx, &scope_id)?;

        // 8) 唯一被写入的既有行：决策节点自身——claim 记答案，status 置 verified。
        let claim =
            json!({ "choices": chosen, "note": note, "reason": reason, "answered_at": now });
        let n = tx.execute(
            "UPDATE tasks SET status = 'verified', verdict = 'verified', claim_json = ?2,
                    lease_until = NULL, budget_remaining_ms = NULL, updated_at = ?3
             WHERE id = ?1 AND status = 'awaiting_input'",
            params![task_id, claim.to_string(), now],
        )?;
        anyhow::ensure!(n == 1, "决策节点状态已变化，请刷新后重试");
        tx.commit()?;
        Ok(HumanAnswerOutcome {
            project_id,
            scope_id,
            decision_task_id: task_id.to_string(),
            choice: chosen,
            note: note.map(str::to_string),
            task_ids: new_ids,
            reason: reason.to_string(),
        })
    }
}

/// 派生检环（D7 操作 5）：事务内读 scope 的全部节点与边（含本轮刚物化的），
/// id 映射成下标后复用 `dag::find_cycle`；成环即 Err——调用方事务不提交，自然回滚。
fn ensure_graph_acyclic(tx: &Transaction<'_>, scope_id: &str) -> Result<()> {
    let mut stmt = tx.prepare("SELECT id FROM tasks WHERE scope_id = ?1 ORDER BY rowid")?;
    let nodes: Vec<String> = stmt
        .query_map(params![scope_id], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let index: HashMap<&str, usize> = nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), i))
        .collect();
    let mut edges: Vec<(usize, usize)> = Vec::new();
    {
        let mut stmt =
            tx.prepare("SELECT task_id, depends_on FROM task_deps WHERE scope_id = ?1")?;
        let rows = stmt.query_map(params![scope_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (down, up) = row?;
            if let (Some(&u), Some(&d)) = (index.get(up.as_str()), index.get(down.as_str())) {
                edges.push((u, d));
            }
        }
    }
    if let Some(cycle) = dag::find_cycle(nodes.len(), &edges) {
        let titles: Vec<String> = cycle
            .iter()
            .filter_map(|i| nodes.get(*i).cloned())
            .collect();
        anyhow::bail!(
            "派生后检测到循环依赖（{}），本次派生已回滚。请调整分支任务定义。",
            titles.join(" → ")
        );
    }
    Ok(())
}
