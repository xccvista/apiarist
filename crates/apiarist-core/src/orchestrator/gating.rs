//! 调度依赖门控与失败传播（台账 D4）。
//!
//! 两条规则共用「上游死/活」一个口径：上游 verified 才算活；failed / cancelled /
//! skipped（含传递闭包，SQL 递归在 `Store::unsatisfied_task_ids`）都算死。
//! - **传播**：出现死上游时，把传递不可达且仍 pending 的下游置 `skipped` 并逐个落
//!   terminal 事件。cancelled 与 failed 同等对待——用户取消上游与上游失败一样让下游
//!   永远跑不成，只传播 failed 会让这些下游卡到 scope 收敛不了。
//! - **门控**：ready 集只含「全部上游 verified」的 pending 任务，其余留在 pending
//!   等下一轮 tick（≤500ms 重扫，不引入新唤醒通道）。
//!
//! 传播挂在 tick 的候选挑选之前（每 tick 一遍、幂等）：失败收口点分散在 worker 线程 /
//! RPC / 工具面多处（都走 `finish_task`），逐点挂钩既漏又乱；tick 是唯一的调度驱动，
//! 在这里收口才能覆盖全部失败路径。

use crate::logging::LogErr;
use crate::state::{ScopeRow, TaskEventInput};
use anyhow::Result;
use serde_json::json;
use std::collections::HashMap;

use super::types::Orchestrator;

impl Orchestrator {
    /// 失败传播：死上游的传递不可达 pending 下游 → skipped（单事务，Store 收口）+
    /// 逐条 terminal 事件。返回置 skipped 的任务数。
    pub(super) fn propagate_skipped(&self, scope: &ScopeRow) -> Result<usize> {
        let dead = self.store.unsatisfied_task_ids(&scope.id)?;
        if dead.is_empty() {
            return Ok(0);
        }
        let n = self.store.mark_skipped(&dead)?;
        for id in &dead {
            self.emit(TaskEventInput {
                project_id: &scope.project_id,
                scope_id: Some(&scope.id),
                task_id: Some(id),
                kind: "task.skipped",
                category: "terminal",
                message: "上游失败 / 取消 / 跳过，任务传递不可达，置为跳过",
                payload: Some(&json!({})),
                dedupe_key: Some(&format!("skipped-{id}")),
            })
            .ignore_with_log("编排事件补记");
        }
        Ok(n)
    }

    /// 依赖门控：返回「全部上游 verified」的 ready pending 任务 id 集合。
    /// 无边任务恒 ready；上游还在 pending/running 的任务本轮不进 ready。
    /// 死上游的下游理论上已被 `propagate_skipped` 置 skipped，这里按状态再挡一道兜底。
    pub(super) fn ready_ids(
        &self,
        scope: &ScopeRow,
        tasks: &[crate::state::TaskRow],
    ) -> Result<Vec<String>> {
        let deps = self.store.list_task_deps(&scope.id)?;
        if deps.is_empty() {
            return Ok(tasks
                .iter()
                .filter(|t| t.status == "pending")
                .map(|t| t.id.clone())
                .collect());
        }
        // 下游 id → 上游 id 列表；边里的任务必然在同 scope 的 tasks 全量里。
        let mut ups: HashMap<&str, Vec<&str>> = HashMap::new();
        for (down, up) in &deps {
            ups.entry(down.as_str()).or_default().push(up.as_str());
        }
        let status_of = |id: &str| {
            tasks
                .iter()
                .find(|t| t.id == id)
                .map(|t| t.status.as_str())
                .unwrap_or("verified") // 边指向已不存在的任务：按放行处理，不堵死调度
        };
        Ok(tasks
            .iter()
            .filter(|t| t.status == "pending")
            .filter(|t| {
                ups.get(t.id.as_str())
                    .map(|us| us.iter().all(|u| status_of(u) == "verified"))
                    .unwrap_or(true)
            })
            .map(|t| t.id.clone())
            .collect())
    }
}
