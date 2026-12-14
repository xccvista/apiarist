//! Store 领域方法：会话任务清单（plan，schema v21）。
//!
//! §26.1 的裁定是「plan 是**会话级单例、全量替换，不是消息**」，所以它不住在 append-only
//! 的 `messages` 里：每个会话最多一行 `session_plan`，工具 `update_plan` 每次调用整表替换。
//! 会话流里那张 `kind="plan"` 卡由读路径（`session/load`）投影出来，重连即可重建，
//! 不需要新的 RPC 方法，也不给消息表添脏数据。

use super::*;
use anyhow::Result;
use rusqlite::params;
use serde_json::{json, Value};

/// 投影行的消息类型（v8 `messages.kind` 词表内，视图 `CardKind::Plan` 认它）。
pub(crate) const PLAN_KIND: &str = "plan";

/// 投影行的固定 id：真实消息是 SQLite 自增**正**整数，`-1` 永不冲突；
/// plan 是单例，固定 id 也让视图的稳定 key（`db--1`）在刷新前后保持一致。
pub(crate) const PLAN_ROW_ID: i64 = -1;

/// 清单 → `items` 数组正文。字段名以视图既有渲染为准（`items[].text` / `items[].done`）。
fn items_value(tasks: &[PlanTask]) -> Value {
    Value::Array(
        tasks
            .iter()
            .map(|t| json!({ "text": t.text, "done": t.done }))
            .collect(),
    )
}

impl Store {
    /// 全量替换会话的任务清单；`tasks` 为空即清空（删行，读路径随即不再投影卡片）。
    ///
    /// 刻意不刷 `sessions.updated_at`：清单是会话的进行中状态，一轮里会替换好几次，
    /// 每刷一次就把会话顶到列表最前。真正的新内容是同轮的 assistant 行，它们会刷。
    ///
    /// # Errors
    /// 会话不存在（`session_plan.session_id` 外键）或 SQL 失败时返回错误。
    pub fn set_session_plan(&self, session_id: &str, tasks: &[PlanTask]) -> Result<()> {
        let conn = self.conn();
        if tasks.is_empty() {
            conn.execute(
                "DELETE FROM session_plan WHERE session_id = ?1",
                params![session_id],
            )?;
            return Ok(());
        }
        conn.execute(
            "INSERT INTO session_plan(session_id, items_json, updated_at)
             VALUES (?1, ?2, ?3)
             ON CONFLICT(session_id) DO UPDATE
               SET items_json = excluded.items_json, updated_at = excluded.updated_at",
            params![
                session_id,
                items_value(tasks).to_string(),
                Utc::now().to_rfc3339()
            ],
        )?;
        Ok(())
    }

    /// 读出会话的任务清单；没有清单（或正文损坏）时 `None`。
    pub fn session_plan(&self, session_id: &str) -> Result<Option<Vec<PlanTask>>> {
        Ok(self.plan_raw(session_id)?.map(|(items, _)| items))
    }

    /// 会话流投影行：排在真实消息**之后**的 `kind="plan"` 单例卡。
    ///
    /// 只给 UI 读路径用；模型上下文走 [`Store::list_messages`]，**不含**这一行——
    /// 清单不是对话内容，回灌给模型只会占上下文、还容易被当成历史事实复述。
    /// 空清单不投影（视图对空 `items` 会退回按正文逐行解析，会渲染出脏条目）。
    pub fn session_plan_row(&self, session_id: &str) -> Result<Option<MessageRow>> {
        let Some((tasks, updated_at)) = self.plan_raw(session_id)? else {
            return Ok(None);
        };
        if tasks.is_empty() {
            return Ok(None);
        }
        Ok(Some(MessageRow {
            id: PLAN_ROW_ID,
            session_id: session_id.to_string(),
            role: "assistant".into(),
            content: json!({ "items": items_value(&tasks) }).to_string(),
            reasoning: None,
            usage: None,
            created_at: updated_at,
            tool_json: None,
            kind: PLAN_KIND.into(),
        }))
    }

    /// 一次查询同时取清单与更新时间，供上面两个读方法共用。
    /// 正文损坏只按「无清单」处理并记日志，不把整次会话加载打断。
    fn plan_raw(&self, session_id: &str) -> Result<Option<(Vec<PlanTask>, String)>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                "SELECT items_json, updated_at FROM session_plan WHERE session_id = ?1",
                params![session_id],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .ok();
        let Some((raw, updated_at)) = row else {
            return Ok(None);
        };
        match serde_json::from_str::<Vec<PlanTask>>(&raw) {
            Ok(tasks) => Ok(Some((tasks, updated_at))),
            Err(e) => {
                log::warn!("会话 {session_id} 的任务清单正文损坏，按无清单处理：{e}");
                Ok(None)
            }
        }
    }
}
