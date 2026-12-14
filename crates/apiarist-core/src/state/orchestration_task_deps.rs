//! Store 领域方法：编排 DAG 依赖边（`task_deps`，v24）。
//!
//! 边的**合法性**（mode 生边、检环、下标越界）全在 `orchestrator::dag` 纯函数层，
//! 创建面在**建 scope 之前**校验完才落任务；本模块只负责把下标边翻译成 task id 落库。
//! D4 的调度传播查询（`unsatisfied_task_ids` / `mark_skipped`）也归这里；
//! 「谁进 ready」的语义判定在 `orchestrator::gating`，本模块只做 SQL 收口。

use super::*;
use anyhow::{Context, Result};
use rusqlite::params;

impl Store {
    /// 建图收口（台账 D3）：任务落库后，把 `orchestrator::dag::build_edges` 产出的
    /// 下标边翻译成 task id 写进 `task_deps`。`edges` 为 `(上游下标, 下游下标)`，
    /// 下标同时索引 `task_ids`。重复边由主键吞掉（INSERT OR IGNORE）。
    pub fn add_task_deps(
        &self,
        scope_id: &str,
        task_ids: &[String],
        edges: &[(usize, usize)],
    ) -> Result<()> {
        let conn = self.conn();
        for &(up, down) in edges {
            let up_id = task_ids
                .get(up)
                .with_context(|| format!("DAG 上游下标 {up} 越界（任务数 {}）", task_ids.len()))?;
            let down_id = task_ids.get(down).with_context(|| {
                format!("DAG 下游下标 {down} 越界（任务数 {}）", task_ids.len())
            })?;
            conn.execute(
                "INSERT OR IGNORE INTO task_deps(scope_id, task_id, depends_on)
                 VALUES (?1, ?2, ?3)",
                params![scope_id, down_id, up_id],
            )?;
        }
        Ok(())
    }

    /// 读一个编排的全部依赖边，返回 `(下游, 上游)` 任务 id 对。
    /// 测试断言与 D4 调度门控（反查未满足上游的 pending 任务）都走这里。
    pub fn list_task_deps(&self, scope_id: &str) -> Result<Vec<(String, String)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT task_id, depends_on FROM task_deps WHERE scope_id = ?1 ORDER BY rowid",
        )?;
        let rows = stmt
            .query_map(params![scope_id], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 上游失败 / 取消 / 跳过（D4）：把**传递不可达且仍在 pending** 的下游置 `skipped`。
    /// 多条 UPDATE 包在一个事务里整体生效；返回实际置跳过的任务数（幂等，重复调用为 0）。
    /// 只动 pending——running 不回收（参数只影响新调度），其余状态本就不该进来。
    /// 入参不带 scope_id：`ids` 由 `unsatisfied_task_ids(scope)` 按 scope 选出。
    pub fn mark_skipped(&self, ids: &[String]) -> Result<usize> {
        if ids.is_empty() {
            return Ok(0);
        }
        let mut conn = self.conn();
        let now = now_ms();
        let tx = conn.transaction()?;
        let mut n = 0;
        for id in ids {
            n += tx.execute(
                "UPDATE tasks SET status = 'skipped', lease_until = NULL,
                        budget_remaining_ms = NULL, updated_at = ?2
                 WHERE id = ?1 AND status = 'pending'",
                params![id, now],
            )?;
        }
        tx.commit()?;
        Ok(n)
    }

    /// 依赖门控（D4）：pending 任务中，**上游链上存在死上游**（failed/cancelled/skipped）
    /// 的那些任务 id。递归 CTE 沿 `task_deps` 反查传递闭包，与 `mark_skipped` 同一判定口径，
    /// 传播（整批置 skipped）与门控（不启动）都以此为准。
    pub fn unsatisfied_task_ids(&self, scope_id: &str) -> Result<Vec<String>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "WITH RECURSIVE dead(task) AS (
                 SELECT task_id FROM task_deps
                  WHERE scope_id = ?1
                    AND depends_on IN (SELECT id FROM tasks
                                       WHERE scope_id = ?1
                                         AND status IN ('failed','cancelled','skipped'))
                UNION
                 SELECT d.task_id FROM task_deps d
                  JOIN dead ON dead.task = d.depends_on
                  WHERE d.scope_id = ?1
             )
             SELECT DISTINCT task FROM dead
              WHERE task IN (SELECT id FROM tasks
                                WHERE scope_id = ?1 AND status = 'pending')
              ORDER BY task",
        )?;
        let rows = stmt
            .query_map(params![scope_id], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
