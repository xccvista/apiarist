//! CLI 命令：knowledge 卡片域（卡片新增/裁定、pending 队列、show、revoke）。

use anyhow::{anyhow, Result};
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn knowledge_cmd_card(c: &mut Client, cmd: KnowledgeCmd) -> Result<()> {
    match cmd {
        KnowledgeCmd::Revoke { snapshot_id, note } => {
            let r = c
                .call(
                    "knowledge/snapshot/revoke",
                    json!({ "snapshotId": snapshot_id, "note": note }),
                    |_| {},
                )
                .await?;
            println!(
                "已撤销 seq {}（历史保留）",
                r["snapshot"]["seq"].as_i64().unwrap_or(0)
            );
        }
        KnowledgeCmd::Show { snapshot_id } => {
            let r = c
                .call(
                    "knowledge/snapshot/get",
                    json!({ "snapshotId": snapshot_id }),
                    |_| {},
                )
                .await?;
            let s = &r["snapshot"];
            println!(
                "快照 seq {} · {} · 文档 {} · hash {}",
                s["seq"].as_i64().unwrap_or(0),
                s["status"].as_str().unwrap_or(""),
                s["doc_count"].as_i64().unwrap_or(0),
                s["content_hash"].as_str().unwrap_or(""),
            );
            println!(
                "作者 {} · 备注 {}",
                s["author"].as_str().unwrap_or(""),
                s["note"].as_str().unwrap_or("")
            );
            if let Some(link) = r["deepLink"].as_str() {
                println!("深链 {link}");
            }
            println!("--- 冻结文档（只读）---");
            for d in r["docs"].as_array().cloned().unwrap_or_default() {
                println!(
                    "  {} · {} · {} 字节",
                    d["name"].as_str().unwrap_or(""),
                    d["content_hash"].as_str().unwrap_or(""),
                    d["body"].as_str().map(|b| b.len()).unwrap_or(0),
                );
            }
            println!("--- 知识卡 ---");
            for card in r["cards"].as_array().cloned().unwrap_or_default() {
                println!(
                    "  [{}] {} · {}",
                    card["status"].as_str().unwrap_or(""),
                    card["title"].as_str().unwrap_or(""),
                    card["body"].as_str().unwrap_or(""),
                );
            }
        }
        KnowledgeCmd::CardAdd {
            snapshot_id,
            title,
            body,
            status,
        } => {
            let r = c
                .call(
                    "knowledge/card/create",
                    json!({ "snapshotId": snapshot_id, "title": title, "body": body, "status": status }),
                    |_| {},
                )
                .await?;
            println!(
                "已添加知识卡 {}（{}）",
                r["card"]["id"].as_str().unwrap_or(""),
                r["card"]["status"].as_str().unwrap_or("")
            );
        }
        KnowledgeCmd::Pending { project, spec_id } => {
            let mut params = json!({});
            if let Some(p) = project {
                params["projectId"] = json!(p);
            }
            if let Some(s) = spec_id {
                params["specId"] = json!(s);
            }
            let r = c.call("knowledge/pending/list", params, |_| {}).await?;
            println!(
                "{:<38} {:<8} {:<6} {:<10} 标题",
                "CARD", "状态", "SEQ", "SPEC"
            );
            for card in r["items"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<38} {:<8} {:<6} {:<10} {}",
                    card["id"].as_str().unwrap_or(""),
                    card["status"].as_str().unwrap_or(""),
                    card["seq"].as_i64().unwrap_or(0),
                    card["spec_name"].as_str().unwrap_or(""),
                    card["title"].as_str().unwrap_or(""),
                );
                println!("  深链 {}", card["deepLink"].as_str().unwrap_or(""));
            }
        }
        KnowledgeCmd::CardDecide { card_id, status } => {
            let r = c
                .call(
                    "knowledge/card/decide",
                    json!({ "cardId": card_id, "status": status }),
                    |_| {},
                )
                .await?;
            println!(
                "已裁定知识卡 {} → {}",
                r["card"]["id"].as_str().unwrap_or(""),
                r["card"]["status"].as_str().unwrap_or("")
            );
            if let Some(link) = r["deepLink"].as_str() {
                println!("深链 {link}");
            }
        }
        _ => return Err(anyhow!("未处理的子命令")),
    }
    Ok(())
}

pub(crate) fn read_json_file(path: &str) -> Result<serde_json::Value> {
    let text = std::fs::read_to_string(path).map_err(|e| anyhow!("读取 {path} 失败：{e}"))?;
    serde_json::from_str(&text).map_err(|e| anyhow!("解析 {path} 失败：{e}"))
}
