//! CLI 命令：chain。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn chain_cmd(cmd: ChainCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        ChainCmd::Show { spec_id } => {
            let r = c
                .call("chain/projection", json!({ "specId": spec_id }), |_| {})
                .await?;
            let p = &r["projection"];
            println!(
                "{}（{}）· 修订 {} · 需求 {} 条 · 收件箱待裁定 {} · 知识未决 {}",
                p["spec"]["name"].as_str().unwrap_or(""),
                p["spec"]["id"].as_str().unwrap_or(""),
                p["revision"]["rev"]
                    .as_i64()
                    .map(|v| v.to_string())
                    .unwrap_or_else(|| "—".into()),
                p["requirements"].as_array().map(|a| a.len()).unwrap_or(0),
                p["pending"].as_i64().unwrap_or(0),
                p["knowledge_pending"].as_i64().unwrap_or(0),
            );
            for seg in p["segments"].as_array().cloned().unwrap_or_default() {
                let status = seg["status"].as_str().unwrap_or("");
                let mark = match status {
                    "done" => "✓",
                    "warn" => "!",
                    _ => "·",
                };
                println!(
                    "  {mark} {:<26} {:<6} {}",
                    seg["name"].as_str().unwrap_or(""),
                    status,
                    seg["summary"].as_str().unwrap_or(""),
                );
                for item in seg["items"].as_array().cloned().unwrap_or_default() {
                    println!(
                        "      {} · {} {} · {}",
                        item["requirement_key"].as_str().unwrap_or(""),
                        item["kind"].as_str().unwrap_or(""),
                        item["ref_id"].as_str().unwrap_or(""),
                        item["label"].as_str().unwrap_or(""),
                    );
                }
            }
        }
        ChainCmd::RequirementAdd {
            spec_id,
            key,
            title,
            acceptance,
        } => {
            let r = c
                .call(
                    "chain/requirement/add",
                    json!({
                        "specId": spec_id, "key": key, "title": title, "acceptance": acceptance
                    }),
                    |_| {},
                )
                .await?;
            println!(
                "已追加需求 {}（{}）",
                r["requirement"]["key"].as_str().unwrap_or(""),
                r["requirement"]["id"].as_str().unwrap_or(""),
            );
        }
        ChainCmd::Link {
            spec_id,
            requirement_id,
            kind,
            r#ref,
            segment,
        } => {
            let r = c
                .call(
                    "chain/link",
                    json!({
                        "specId": spec_id,
                        "requirementId": requirement_id,
                        "kind": kind,
                        "refId": r#ref,
                        "segment": segment,
                    }),
                    |_| {},
                )
                .await?;
            println!(
                "链路引用{}",
                if r["inserted"].as_bool().unwrap_or(false) {
                    "已写入"
                } else {
                    "已存在（幂等）"
                }
            );
        }
    }
    Ok(())
}
