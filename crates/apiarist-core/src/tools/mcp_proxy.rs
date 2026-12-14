//! MCP 延迟披露的代理工具（B1，ADR 0010 §4A）：`tool_search` 与 `mcp_invoke`。
//!
//! 整池延迟期请求里只有目录 + 这两个代理工具：`tool_search` 按关键词发现
//! 延迟池里的完整 schema（只读、免授权）；`mcp_invoke` 按 `<server>__<tool>`
//! 执行——走与内联 MCP 工具**同一套**授权门 / 校验 / 审计 / 超时取消，
//! 不开任何旁路。

use super::mcp::mcp_call;
use super::{ToolEnv, ToolOutcome};
use crate::mcp::registry::deferred::{render_catalog, search_definitions};
use anyhow::Result;
use serde_json::{json, Value};
use tokio::sync::watch;

/// `tool_search` 单次返回的 schema 上限——完整 schema 很占上下文，宁可多轮检索。
const SEARCH_LIMIT: usize = 5;

/// 延迟期的两个代理工具定义（恒内联，随 B2 窗口冻结）。
pub fn definitions() -> Vec<Value> {
    vec![
        super::defs::def(
            "tool_search",
            "在延迟披露的 MCP 工具池里按关键词检索工具并返回完整参数 schema。延迟期目录只列名称与简述；需要调用某个 MCP 工具前，先用本工具拿到它的完整 schema，再用 mcp_invoke 调用。",
            json!({
                "type": "object",
                "properties": {
                    "query": {"type": "string", "description": "检索关键词（工具名或功能描述中的词）"},
                    "limit": {"type": "integer", "description": "最多返回几个（可选，默认 5）"}
                },
                "required": ["query"]
            }),
        ),
        super::defs::def(
            "mcp_invoke",
            "调用一个延迟披露的 MCP 工具。tool 必须是完整的 <server>__<tool> 名（先经 tool_search 确认存在与参数 schema）；arguments 须符合该工具的参数 schema。授权、校验、审计与内联 MCP 工具完全相同。",
            json!({
                "type": "object",
                "properties": {
                    "tool": {"type": "string", "description": "完整工具名 <server>__<tool>"},
                    "arguments": {"type": "object", "description": "符合该工具 schema 的参数对象"}
                },
                "required": ["tool"]
            }),
        ),
    ]
}

/// 延迟期每请求恒载的 server 分组目录文本。`reg` 为 None 时返回空串。
pub fn catalog_text(reg: Option<&crate::mcp::McpRegistry>) -> String {
    let Some(reg) = reg else {
        return String::new();
    };
    render_catalog(&reg.deferred_entries(), 2_000)
}

/// `tool_search`：关键词检索延迟池，返回命中工具的完整定义。
pub async fn tool_search(
    env: &ToolEnv<'_>,
    _cancel_rx: &mut watch::Receiver<bool>,
    args: &Value,
) -> Result<ToolOutcome> {
    let Some(reg) = env.mcp else {
        return Ok(ToolOutcome::err(
            "当前未接入任何 MCP server，没有可检索的延迟工具池。",
        ));
    };
    let query = args.get("query").and_then(Value::as_str).unwrap_or("");
    let limit = args
        .get("limit")
        .and_then(Value::as_u64)
        .unwrap_or(SEARCH_LIMIT as u64)
        .min(SEARCH_LIMIT as u64) as usize;
    let entries = reg.deferred_entries();
    let hits = search_definitions(&entries, query, limit);
    if hits.is_empty() {
        return Ok(ToolOutcome::ok(format!(
            "没有命中「{query}」的延迟工具。可换关键词重试；完整目录见系统提示中的 MCP 工具目录。"
        )));
    }
    let text = hits
        .iter()
        .map(|(_name, def)| {
            serde_json::to_string_pretty(def).unwrap_or_else(|_| "（schema 序列化失败）".into())
        })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(ToolOutcome::ok(format!(
        "命中 {} 个延迟工具（完整 schema 如下；用 mcp_invoke 调用）：\n{text}",
        hits.len()
    )))
}

/// `mcp_invoke`：执行延迟池工具。参数缺失/类型不对给可行动文案；
/// 执行与授权完全复用 [`super::mcp::mcp_call`]。
pub async fn mcp_invoke(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    args: &Value,
) -> Result<ToolOutcome> {
    let Some(name) = args
        .get("tool")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    else {
        return Ok(ToolOutcome::err(
            "缺少 tool 参数：须给出完整工具名 <server>__<tool>（可先用 tool_search 检索）。",
        ));
    };
    let arguments = match args.get("arguments") {
        None | Some(Value::Null) => Value::Object(Default::default()),
        Some(v @ Value::Object(_)) => v.clone(),
        Some(_) => {
            return Ok(ToolOutcome::err(
                "arguments 必须是 JSON 对象（可为空对象 {}）。",
            ));
        }
    };
    mcp_call(env, cancel_rx, name, &arguments).await
}
