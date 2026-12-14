//! 任务清单工具：`update_plan`（免授权，只写 `session_plan` 表）。
//!
//! 这是 plan 的**唯一**生产者（§26.1 裁定 D1 只解除到 `approval` + `plan`）：内核没有别的
//! 清单事实源——ACP 式 `session/update` 的 plan 事件我们没有，正文里的 `- [ ]` 又属于消息、
//! 天然是一次性的。所以清单由模型自己声明，语义与 ACP 的 plan 一致：**全量替换会话级单例**，
//! 不是增量、也不是消息。

use super::{ToolEnv, ToolOutcome};
use crate::state::PlanTask;
use anyhow::Result;
use serde_json::Value;

/// 单次提交的任务条数上限：清单是给人读的，长了就没法一眼看清，也防止把整段正文塞进来。
const MAX_PLAN_TASKS: usize = 40;

/// 任务文案可接受的字段名（模型惯用的几种写法都收）。
const TEXT_KEYS: [&str; 6] = ["text", "content", "title", "task", "name", "label"];

/// 视为「已完成」的状态值（`done` 不是布尔时才回退到这里）。
const DONE_STATES: [&str; 5] = ["completed", "complete", "done", "完成", "已完成"];

/// 全量替换会话任务清单。
///
/// 免授权：既不碰文件系统也不起进程，写的是自己会话的一行状态。
/// 参数不合契约按工具失败返回（让模型重试），不当成内核错误往上抛。
pub(super) fn update_plan(env: &ToolEnv<'_>, args: &Value) -> Result<ToolOutcome> {
    let Some(tasks) = parse_tasks(args) else {
        return Ok(ToolOutcome::err(
            "参数不合契约：需要 {\"tasks\": [{\"text\": \"任务\", \"status\": \"pending|in_progress|completed\"}]}，\
             或 {\"tasks\": [\"任务\", …]}；提交的是**完整**清单（全量替换），空数组表示清空。",
        ));
    };
    if tasks.len() > MAX_PLAN_TASKS {
        return Ok(ToolOutcome::err(format!(
            "任务清单过长（{} 项，上限 {MAX_PLAN_TASKS} 项）；请合并步骤后重新提交完整清单。",
            tasks.len()
        )));
    }
    env.store.set_session_plan(env.session_id, &tasks)?;
    let done = tasks.iter().filter(|t| t.done).count();
    // 只回一句结论：清单本身已经在会话流里以卡片呈现，不必让模型再复述一遍。
    Ok(ToolOutcome::ok(if tasks.is_empty() {
        "已清空任务清单".to_string()
    } else {
        format!("已更新任务清单：共 {} 项，完成 {done} 项", tasks.len())
    }))
}

/// 解析模型给的清单参数。
///
/// `None` = 参数不合契约（缺数组、不是数组、某项既不是对象也不是字符串、文案为空、
/// 条数越界）；`Some(空数组)` 是合法入参，表示清空。
fn parse_tasks(args: &Value) -> Option<Vec<PlanTask>> {
    let raw = args.get("tasks").or_else(|| args.get("items"))?;
    let items = raw.as_array()?;
    if items.len() > MAX_PLAN_TASKS {
        return None;
    }
    let mut out = Vec::with_capacity(items.len());
    for it in items {
        if let Some(s) = it.as_str() {
            let text = s.trim();
            if !text.is_empty() {
                out.push(PlanTask {
                    text: text.to_string(),
                    done: false,
                });
            }
            continue;
        }
        let text = TEXT_KEYS
            .iter()
            .filter_map(|k| it.get(*k).and_then(|v| v.as_str()))
            .find(|s| !s.trim().is_empty())?;
        let done = match it.get("done") {
            Some(Value::Bool(b)) => *b,
            _ => it
                .get("status")
                .or_else(|| it.get("state"))
                .and_then(|v| v.as_str())
                .is_some_and(|s| DONE_STATES.contains(&s.trim().to_ascii_lowercase().as_str())),
        };
        out.push(PlanTask {
            text: text.trim().to_string(),
            done,
        });
    }
    Some(out)
}
