//! 编排 worker 审计（D1，决策 1）：worker 会话 fs 工具免审批的代价是**每次工具调用
//! 全量落 `orch.worker.tool` 审计**——旁路只豁免授权，不豁免留痕。
//!
//! 落点在 [`super::execute`]：工具执行完统一记录，detail 带 tool / task_id / scope_id、
//! 截断的参数摘要与结果（ok | err | cancelled），事后可完整回放 worker 做了什么。

use super::ToolEnv;
use crate::audit::{record, AuditEvent};
use serde_json::{json, Value};

/// 参数摘要的截断上限：审计行有界，保留足以定位意图的前缀即可。
const ARGS_EXCERPT_MAX: usize = 500;

/// 记一次 worker 工具调用。仅 `env.audit_only` 时被调用（主会话不走这里，零变化）。
pub(super) fn record_tool_call(env: &ToolEnv<'_>, tool: &str, args: &Value, outcome_ok: bool) {
    let mut excerpt = args.to_string();
    if excerpt.chars().count() > ARGS_EXCERPT_MAX {
        let cut = excerpt
            .char_indices()
            .nth(ARGS_EXCERPT_MAX)
            .map(|(i, _)| i)
            .unwrap_or(excerpt.len());
        excerpt.truncate(cut);
        excerpt.push_str("…(截断)");
    }
    let mut ev = AuditEvent::new(Some(env.session_id.to_string()), "orch.worker.tool");
    ev.detail = Some(json!({
        "tool": tool,
        "task_id": env.orch_task_id,
        "scope_id": env.orch_scope_id,
        "args_excerpt": excerpt,
        "result": if outcome_ok { "ok" } else { "err" },
    }));
    record(env.store, ev);
}
