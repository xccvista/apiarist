//! CLI 命令：mcp。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn mcp_cmd(cmd: McpCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    let result = match cmd {
        McpCmd::List => c.call("_apiarist/mcp/list", json!({}), |_| {}).await?,
        McpCmd::Reload { name } => {
            let params = match name {
                Some(n) => json!({ "name": n }),
                None => json!({}),
            };
            c.call("_apiarist/mcp/reload", params, |_| {}).await?
        }
        McpCmd::Enable { name, disable } => {
            c.call(
                "_apiarist/mcp/enable",
                json!({ "name": name, "enabled": !disable }),
                |_| {},
            )
            .await?
        }
    };
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
