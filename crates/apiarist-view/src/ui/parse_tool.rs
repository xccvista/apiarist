//! 工具卡负载投影：把内核落库的 `tool_json` 与实时 `tool/update` 事件
//! 统一成工具卡渲染要读的字段（`tool.name` / `status` / `arguments` / `result`）。

use serde_json::{json, Value};

/// 组装工具卡 payload；空参数不写进 payload，让渲染侧退回正文兜底。
fn build_payload(
    name: &str,
    call_id: Option<&Value>,
    arguments: Option<&str>,
    status: &str,
    result: Option<&str>,
) -> Value {
    let mut p = json!({
        "tool": { "name": name },
        "status": status,
    });
    if let Some(id) = call_id {
        p["tool"]["callId"] = id.clone();
    }
    if let Some(args) = arguments.filter(|a| !a.is_empty()) {
        p["arguments"] = json!(args);
    }
    if let Some(r) = result {
        p["result"] = json!(r);
    }
    p
}

/// 历史重载：内核 tool 行的 `tool_json` 形如
/// `{"toolCallId","name","arguments","ok","images"?}`（`agent/tools.rs::record_tool_result`）。
/// `images` 是 C16 的图像缓存元数据（path/mimeType/width/height/bytes），
/// 原样透传进 payload——界面一期不渲染图片，但数据契约从这里对外可见。
pub(crate) fn tool_row_payload(tool_json: Option<&Value>, content: &str) -> Option<Value> {
    let tj = tool_json?;
    let name = tj
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())?;
    let ok = tj.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
    let mut p = build_payload(
        name,
        tj.get("toolCallId"),
        tj.get("arguments").and_then(|v| v.as_str()),
        if ok { "done" } else { "failed" },
        Some(content),
    );
    if let Some(arr) = tj
        .get("images")
        .and_then(|v| v.as_array())
        .filter(|a| !a.is_empty())
    {
        p["images"] = Value::Array(arr.clone());
    }
    Some(p)
}

/// 实时 `tool/update` 事件：`phase=start` 还没有结果，`ok` 只在结束时给出。
/// `images` 与历史重载同契约（C16）：result 阶段带图像缓存元数据时原样透传。
pub(crate) fn tool_event_payload(params: &Value) -> Option<Value> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())?;
    let phase = params.get("phase").and_then(|v| v.as_str()).unwrap_or("");
    let status = if phase == "start" {
        "running"
    } else if params.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
        "done"
    } else {
        "failed"
    };
    let mut p = build_payload(
        name,
        params.get("callId"),
        params.get("arguments").and_then(|v| v.as_str()),
        status,
        params.get("output").and_then(|v| v.as_str()),
    );
    if let Some(arr) = params
        .get("images")
        .and_then(|v| v.as_array())
        .filter(|a| !a.is_empty())
    {
        p["images"] = Value::Array(arr.clone());
    }
    Some(p)
}

/// 从工具名拆 MCP 来源：内核把 MCP 工具注册为 `{server}__{tool}`
/// （`mcp/registry/discovery.rs:119`），内建工具名不含 `__`。
/// 按**第一个** `__` 切（工具名自身可能再含 `__`）；任一侧为空按内建工具处理返回 None。
pub(crate) fn mcp_tool_source(name: &str) -> Option<(&str, &str)> {
    let (server, tool) = name.split_once("__")?;
    (!server.is_empty() && !tool.is_empty()).then_some((server, tool))
}
