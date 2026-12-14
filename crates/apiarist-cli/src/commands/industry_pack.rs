//! CLI 命令：industry pack 注册与编辑（list/show/register/edit/patch/contract）。

use anyhow::{anyhow, Result};
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;
use crate::commands::*;

pub(crate) async fn industry_cmd(cmd: IndustryCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        IndustryCmd::Contract => {
            let r = c.call("industry/contract", json!({}), |_| {}).await?;
            let k = &r["contract"];
            println!("内核能力（9 项）");
            for (i, item) in k["capabilities"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .enumerate()
            {
                println!("  {}. {}", i + 1, item.as_str().unwrap_or(""));
            }
            println!("行业基座 14 组声明");
            for (i, item) in k["groups"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .enumerate()
            {
                println!("  {}. {}", i + 1, item.as_str().unwrap_or(""));
            }
            println!("接入 10 步");
            for (i, item) in k["steps"]
                .as_array()
                .cloned()
                .unwrap_or_default()
                .iter()
                .enumerate()
            {
                println!("  {}. {}", i + 1, item.as_str().unwrap_or(""));
            }
            println!("\n{}", k["notice"].as_str().unwrap_or(""));
        }
        IndustryCmd::List { include_deleted } => {
            let r = c
                .call(
                    "industry/list",
                    json!({ "includeDeleted": include_deleted }),
                    |_| {},
                )
                .await?;
            println!(
                "{:<20} {:<8} {:<10} {:<8} {:<6} {:<6} 名称",
                "ID", "rev", "版本", "草稿", "项目", "状态"
            );
            for p in r["packs"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<20} {:<8} {:<10} {:<8} {:<6} {:<6} {}",
                    p["id"].as_str().unwrap_or(""),
                    p["rev"].as_i64().unwrap_or(0),
                    p["version"].as_str().unwrap_or(""),
                    p["draft_rev"]
                        .as_i64()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "—".into()),
                    p["project_count"].as_i64().unwrap_or(0),
                    if p["deleted"].as_bool().unwrap_or(false) {
                        "已删除"
                    } else {
                        "活跃"
                    },
                    p["name"].as_str().unwrap_or(""),
                );
            }
        }
        IndustryCmd::Show { pack_id } => {
            let r = c
                .call("industry/get", json!({ "packId": pack_id }), |_| {})
                .await?;
            let p = &r["pack"];
            println!(
                "{}（{}）· rev {} · 版本 {} · digest {}",
                p["name"].as_str().unwrap_or(""),
                p["id"].as_str().unwrap_or(""),
                p["rev"].as_i64().unwrap_or(0),
                p["version"].as_str().unwrap_or(""),
                p["digest"].as_str().unwrap_or(""),
            );
            println!(
                "  行业 {} · 项目 {} · 状态 {}",
                p["industry"].as_str().unwrap_or("通用"),
                p["project_count"].as_i64().unwrap_or(0),
                if p["deleted"].as_bool().unwrap_or(false) {
                    "已删除"
                } else {
                    "活跃"
                },
            );
            if let Some(d) = r.get("draft").filter(|v| !v.is_null()) {
                println!(
                    "  --- 草稿 rev {}（基于 rev {}）· 变更 {} 项 · {}",
                    d["rev"].as_i64().unwrap_or(0),
                    d["base_rev"].as_i64().unwrap_or(0),
                    d["changes"]["changedCount"].as_i64().unwrap_or(0),
                    d["note"].as_str().unwrap_or(""),
                );
                for (field, change) in d["changes"]["fields"]
                    .as_object()
                    .cloned()
                    .unwrap_or_default()
                {
                    println!("    {field}: {} → {}", change["before"], change["after"]);
                }
            }
            println!("  --- 最近修订 ---");
            for h in r["history"].as_array().cloned().unwrap_or_default() {
                println!(
                    "  rev {} · {} · {} · {}",
                    h["rev"].as_i64().unwrap_or(0),
                    h["author"].as_str().unwrap_or(""),
                    h["published_at"].as_i64().unwrap_or(0),
                    h["digest"].as_str().unwrap_or(""),
                );
            }
        }
        IndustryCmd::Register { file, note, author } => {
            let data = read_json_file(&file)?;
            let r = c
                .call(
                    "industry/register",
                    json!({ "data": data, "note": note, "author": author.unwrap_or_else(|| "user".into()) }),
                    |_| {},
                )
                .await?;
            println!(
                "已注册 {}（rev {} · digest {}）",
                r["pack"]["id"].as_str().unwrap_or(""),
                r["pack"]["rev"].as_i64().unwrap_or(0),
                r["pack"]["digest"].as_str().unwrap_or(""),
            );
        }
        IndustryCmd::Edit {
            pack_id,
            file,
            note,
            author,
        } => {
            let data = read_json_file(&file)?;
            let r = c
                .call(
                    "industry/edit",
                    json!({
                        "packId": pack_id,
                        "data": data,
                        "note": note,
                        "author": author.unwrap_or_else(|| "user".into()),
                    }),
                    |_| {},
                )
                .await?;
            println!(
                "已生成草稿 rev {}（基于 rev {}）· 变更 {} 项",
                r["draft"]["rev"].as_i64().unwrap_or(0),
                r["draft"]["base_rev"].as_i64().unwrap_or(0),
                r["draft"]["changes"]["changedCount"].as_i64().unwrap_or(0),
            );
        }
        IndustryCmd::Patch {
            pack_id,
            pointer,
            value,
            author,
        } => {
            let value: serde_json::Value =
                serde_json::from_str(&value).map_err(|e| anyhow!("值不是合法 JSON：{e}"))?;
            let r = c
                .call(
                    "industry/draft_patch",
                    json!({
                        "packId": pack_id,
                        "pointer": pointer,
                        "value": value,
                        "author": author.unwrap_or_else(|| "user".into()),
                    }),
                    |_| {},
                )
                .await?;
            println!(
                "字段已写入草稿 rev {}（基于 rev {}）· 变更 {} 项",
                r["draft"]["rev"].as_i64().unwrap_or(0),
                r["draft"]["base_rev"].as_i64().unwrap_or(0),
                r["draft"]["changes"]["changedCount"].as_i64().unwrap_or(0),
            );
        }
        other => return industry_cmd_lifecycle(&mut c, other).await,
    }
    Ok(())
}
