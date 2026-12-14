//! CLI 命令：settings。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn settings_cmd(cmd: SettingsCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        SettingsCmd::Get => {
            let r = c.call("settings/get", json!({}), |_| {}).await?;
            println!("{}", serde_json::to_string_pretty(&r["values"])?);
            if let Some(schema) = r["schema"].as_array() {
                println!("\n可调项：");
                for s in schema {
                    println!(
                        "  {:<26} 默认 {:<6} 范围 {}{}{}",
                        s["key"].as_str().unwrap_or(""),
                        s["default"].as_str().unwrap_or(""),
                        s["min"].as_i64().map(|n| n.to_string()).unwrap_or_default(),
                        if s["min"].is_null() { "" } else { "–" },
                        s["max"].as_i64().map(|n| n.to_string()).unwrap_or_else(|| {
                            if s["min"].is_null() {
                                "bool".into()
                            } else {
                                String::new()
                            }
                        }),
                    );
                }
            }
        }
        SettingsCmd::Set { key, value } => {
            let parsed: serde_json::Value = serde_json::from_str(&value)
                .unwrap_or_else(|_| serde_json::Value::String(value.clone()));
            let r = c
                .call(
                    "settings/update",
                    json!({ "values": { key: parsed } }),
                    |_| {},
                )
                .await?;
            println!(
                "已更新；当前值：{}",
                serde_json::to_string_pretty(&r["values"])?
            );
        }
    }
    Ok(())
}
