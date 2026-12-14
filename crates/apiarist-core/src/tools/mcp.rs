//! MCP 工具调用。

use super::auth::{audit_denied, authorize, denied, Authz};
use super::{ToolEnv, ToolOutcome};
use crate::audit::{self, AuditEvent};
use crate::permission::Need;
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use tokio::sync::watch;

/// MCP 工具调用：先过 `Broker`（按单个 `<server>__<tool>` 记忆），再走协议调用。
///
/// 外部 server 是独立进程，能力不受 `gate_fs` / `working_dir` 约束；授权详情必须展示
/// server id + 工具名 + **完整参数 JSON**（规范 SHOULD 展示输入，防外泄与误授权）。
pub(super) async fn mcp_call(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    full_name: &str,
    args: &Value,
) -> Result<ToolOutcome> {
    let reg = env.mcp.ok_or_else(|| anyhow!("未知工具: {full_name}"))?;
    let r = reg
        .lookup(full_name)
        .ok_or_else(|| anyhow!("未知工具: {full_name}"))?;
    let detail = format!(
        "MCP server：{}\n工具：{}\n完整参数：\n{}",
        r.server,
        r.tool,
        serde_json::to_string_pretty(args).unwrap_or_else(|_| args.to_string()),
    );
    let approval = match authorize(
        env,
        cancel_rx,
        Need::Mcp {
            server: r.server.clone(),
            tool: r.tool.clone(),
        },
        "mcp",
        &format!("调用外部 MCP 工具 {}", r.full_name),
        &detail,
        "本会话允许将记住：仅此一个 <server>__<tool> 工具（不按整个 server 记忆）",
    )
    .await
    {
        Authz::Allowed(a) => a,
        Authz::Denied(reason) => {
            audit_denied(
                env,
                "mcp_call",
                None,
                json!({ "server": r.server, "tool": r.tool }),
            );
            return Ok(denied(reason, &format!("调用 MCP 工具 {}", r.full_name)));
        }
        Authz::Cancelled => return Ok(ToolOutcome::cancelled()),
    };
    let outcome = reg.call(&r, args, cancel_rx).await;
    // 参数只记 sha256，绝不落原始 JSON（可能含令牌 / 路径）。
    let mut ev = AuditEvent::new(Some(env.session_id.to_string()), "mcp_call");
    ev.approval = Some(approval);
    ev.detail = Some(json!({
        "server": r.server,
        "tool": r.tool,
        "args_sha256": audit::args_hash(args),
    }));
    audit::record(env.store, ev);
    Ok(outcome)
}
