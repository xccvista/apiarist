//! CLI 命令：write_intent。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn write_intent_cmd(cmd: WriteIntentCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        WriteIntentCmd::List { path, state } => {
            let r = c
                .call(
                    "write-intent/list",
                    json!({ "path": path, "state": state }),
                    |_| {},
                )
                .await?;
            println!(
                "{:<38} {:<10} {:<10} {:<20} LEASE",
                "ID", "状态", "会话", "文件"
            );
            for i in r["intents"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<38} {:<10} {:<10} {:<20} {}",
                    i["id"].as_str().unwrap_or(""),
                    i["state"].as_str().unwrap_or(""),
                    i["session_id"].as_str().unwrap_or(""),
                    i["path"].as_str().unwrap_or(""),
                    i["lease_until"]
                        .as_i64()
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "—".into()),
                );
            }
        }
        WriteIntentCmd::Upgrade {
            id,
            session,
            lease_ms,
        } => {
            let r = c
                .call(
                    "write-intent/upgrade",
                    json!({ "id": id, "sessionId": session, "leaseMs": lease_ms }),
                    |_| {},
                )
                .await?;
            println!(
                "已升级 {} → lease_until {}",
                r["intent"]["id"].as_str().unwrap_or(""),
                r["intent"]["lease_until"]
                    .as_i64()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "—".into()),
            );
        }
    }
    Ok(())
}
