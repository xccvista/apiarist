//! CLI 命令：audit。

use anyhow::{anyhow, Result};
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn audit_cmd(cmd: AuditCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        AuditCmd::List {
            session,
            action,
            query,
            limit,
            offset,
        } => {
            let r = c
                .call(
                    "audit/list",
                    json!({
                        "sessionId": session,
                        "action": action,
                        "query": query,
                        "limit": limit,
                        "offset": offset,
                    }),
                    |_| {},
                )
                .await?;
            println!(
                "共 {} 条（本页 {} 条）",
                r["total"].as_i64().unwrap_or(0),
                r["events"].as_array().map(|a| a.len()).unwrap_or(0),
            );
            println!(
                "{:<14} {:<16} {:<24} {:<10} 路径",
                "时间", "会话", "动作", "批准"
            );
            for e in r["events"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<14} {:<16} {:<24} {:<10} {}",
                    e["at"].as_i64().unwrap_or(0),
                    e["session_id"].as_str().unwrap_or("—"),
                    e["action"].as_str().unwrap_or(""),
                    e["approval"].as_str().unwrap_or("—"),
                    e["path"].as_str().unwrap_or("—"),
                );
            }
        }
        AuditCmd::Export {
            session,
            action,
            query,
            out,
        } => {
            let r = c
                .call(
                    "audit/export",
                    json!({ "sessionId": session, "action": action, "query": query }),
                    |_| {},
                )
                .await?;
            let text = serde_json::to_string_pretty(&r)?;
            let head = r["chain"]["head"]
                .as_str()
                .unwrap_or(apiarist_core::audit::CHAIN_GENESIS)
                .to_string();
            match out {
                Some(path) => {
                    std::fs::write(&path, format!("{text}\n"))
                        .map_err(|e| anyhow!("写入 {path} 失败：{e}"))?;
                    println!(
                        "已导出 {} 条到 {path}（hash 链头 {head}）",
                        r["events"].as_array().map(|a| a.len()).unwrap_or(0)
                    );
                }
                None => println!("{text}"),
            }
        }
        AuditCmd::Verify { input, alert } => {
            let text =
                std::fs::read_to_string(&input).map_err(|e| anyhow!("读取 {input} 失败：{e}"))?;
            let doc: serde_json::Value =
                serde_json::from_str(&text).map_err(|e| anyhow!("{input} 不是合法 JSON：{e}"))?;
            let events = if doc.is_array() {
                doc
            } else {
                doc.get("events")
                    .cloned()
                    .ok_or_else(|| anyhow!("{input} 缺少 events 数组"))?
            };
            let r = c
                .call(
                    "audit/verify",
                    json!({ "events": events, "alert": alert }),
                    |_| {},
                )
                .await?;
            if r["ok"].as_bool().unwrap_or(false) {
                println!(
                    "校验通过：{} 条，链头 {}",
                    r["checked"].as_i64().unwrap_or(0),
                    r["head"].as_str().unwrap_or(""),
                );
            } else {
                println!(
                    "校验失败 @{}：{}",
                    r["brokenAt"].as_i64().unwrap_or(-1),
                    r["reason"].as_str().unwrap_or("未知原因"),
                );
                if let Some(id) = r["inboxId"].as_str() {
                    println!("已写入收件箱告警：{id}");
                }
                if let Some(e) = r["alertError"].as_str() {
                    println!("告警写入失败：{e}");
                }
                anyhow::bail!("审计链校验失败");
            }
        }
    }
    Ok(())
}
