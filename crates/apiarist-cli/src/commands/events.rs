//! CLI 命令：events。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn events_cmd(cmd: EventsCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        EventsCmd::Since {
            after,
            client,
            limit,
        } => {
            let r = c
                .call(
                    "events/since",
                    json!({ "after": after, "clientId": client, "limit": limit }),
                    |_| {},
                )
                .await?;
            println!("游标：{}", r["cursor"].as_i64().unwrap_or(after));
            println!("{}", serde_json::to_string_pretty(&r["events"])?);
        }
    }
    Ok(())
}
