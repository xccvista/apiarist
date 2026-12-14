//! `tools/call` 协议分发：超时、取消与结果转换。
//!
//! 授权已在 `tools::execute` 侧过 `Broker`，这里只管协议调用。

use super::{McpRegistry, McpToolRef};
use crate::mcp::convert;
use crate::tools::ToolOutcome;
use rmcp::model::CallToolRequestParams;
use serde_json::Value;
use std::time::Duration;
use tokio::sync::watch;

impl McpRegistry {
    /// 执行 `tools/call`。
    pub async fn call(
        &self,
        r: &McpToolRef,
        args: &Value,
        cancel_rx: &mut watch::Receiver<bool>,
    ) -> ToolOutcome {
        if *cancel_rx.borrow() {
            return ToolOutcome::cancelled();
        }
        let Some(slot) = self.slots.iter().find(|s| s.cfg.name == r.server) else {
            return ToolOutcome::err(format!("MCP server {} 已不在注册表中", r.server));
        };
        let guard = slot.client.lock().await;
        let Some(client) = guard.as_ref() else {
            return ToolOutcome::err(format!(
                "MCP server {} 当前不可用（status={}）；可尝试 `_apiarist/mcp/reload`",
                r.server,
                self.status_of(&r.server),
            ));
        };
        let params = CallToolRequestParams::new(r.tool.clone())
            .with_arguments(args.as_object().cloned().unwrap_or_default());
        let fut = client.call_tool(params);
        tokio::pin!(fut);
        // SDK 的 send_request_cancel_on_drop 在 future 被 drop 时自动发
        // `notifications/cancelled`，所以超时 / 取消分支不需要手工补 request id。
        tokio::select! {
            res = &mut fut => match res {
                Ok(result) => convert::to_outcome(result),
                Err(e) => ToolOutcome::err(convert::error_text(&e)),
            },
            _ = tokio::time::sleep(Duration::from_secs(r.timeout_secs)) => {
                ToolOutcome::err(format!(
                    "MCP 工具 {} 调用超时（{}s），已取消请求；可调大 timeout_secs",
                    r.full_name, r.timeout_secs
                ))
            }
            _ = cancel_rx.changed() => ToolOutcome::cancelled(),
        }
    }
}
