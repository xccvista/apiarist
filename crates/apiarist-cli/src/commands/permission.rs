//! CLI 命令：permission。

use anyhow::{anyhow, Result};
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn permission_cmd(cmd: PermissionCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        PermissionCmd::List {
            session,
            include_revoked,
        } => {
            let mut params = json!({ "includeRevoked": include_revoked });
            if let Some(sid) = session {
                params["sessionId"] = json!(sid);
            }
            let r = c.call("permission/list", params, |_| {}).await?;
            println!(
                "跨重启续用：{}",
                r["crossRestart"].as_bool().unwrap_or(false)
            );
            println!("{}", serde_json::to_string_pretty(&r["grants"])?);
        }
        PermissionCmd::Revoke {
            id,
            session,
            kind,
            server,
            tool,
            reason,
        } => {
            let mut params = serde_json::Map::new();
            for (key, value) in [
                ("grantId", id),
                ("sessionId", session),
                ("kind", kind),
                ("server", server),
                ("tool", tool),
                ("reason", reason),
            ] {
                if let Some(v) = value {
                    params.insert(key.to_string(), json!(v));
                }
            }
            if params.is_empty() {
                return Err(anyhow!("撤销授权需至少一个过滤条件"));
            }
            let r = c.call("permission/revoke", json!(params), |_| {}).await?;
            println!("已撤销 {} 条授权记忆", r["revoked"].as_i64().unwrap_or(0));
        }
    }
    Ok(())
}
