//! CLI 命令：sandbox。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn sandbox_cmd(cmd: SandboxCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        SandboxCmd::Status => {
            let r = c.call("sandbox/status", json!({}), |_| {}).await?;
            println!("宿主：{}", r["os"].as_str().unwrap_or(""));
            println!("隔离生效：{}", r["active"].as_bool().unwrap_or(false));
            println!("说明：{}", r["note"].as_str().unwrap_or(""));
            for m in r["mechanisms"].as_array().cloned().unwrap_or_default() {
                println!(
                    "  [{}] {:<16} {}",
                    if m["available"].as_bool().unwrap_or(false) {
                        "可用"
                    } else {
                        "不可用"
                    },
                    m["id"].as_str().unwrap_or(""),
                    m["detail"].as_str().unwrap_or(""),
                );
            }
        }
    }
    Ok(())
}
