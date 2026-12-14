//! CLI 命令：industry pack 生命周期（publish/discard/import/export/scan/bind/unbind/delete/restore）。

use anyhow::{anyhow, Result};
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;
use crate::commands::*;

pub(crate) async fn industry_cmd_lifecycle(c: &mut Client, cmd: IndustryCmd) -> Result<()> {
    match cmd {
        IndustryCmd::Publish {
            pack_id,
            note,
            author,
        } => {
            let r = c
                .call(
                    "industry/publish",
                    json!({ "packId": pack_id, "note": note, "author": author.unwrap_or_else(|| "user".into()) }),
                    |_| {},
                )
                .await?;
            println!(
                "已发布 rev {} · digest {}",
                r["revision"]["rev"].as_i64().unwrap_or(0),
                r["revision"]["digest"].as_str().unwrap_or(""),
            );
        }
        IndustryCmd::Discard { pack_id, author } => {
            let r = c
                .call(
                    "industry/discard",
                    json!({ "packId": pack_id, "author": author.unwrap_or_else(|| "user".into()) }),
                    |_| {},
                )
                .await?;
            println!("已放弃草稿：{}", r["discarded"].as_bool().unwrap_or(false));
        }
        IndustryCmd::Delete { pack_id, author } => {
            let r = c
                .call(
                    "industry/delete",
                    json!({ "packId": pack_id, "author": author.unwrap_or_else(|| "user".into()) }),
                    |_| {},
                )
                .await?;
            println!("已软删除：{}", r["deleted"].as_bool().unwrap_or(false));
        }
        IndustryCmd::Restore { pack_id, author } => {
            c.call(
                "industry/restore",
                json!({ "packId": pack_id, "author": author.unwrap_or_else(|| "user".into()) }),
                |_| {},
            )
            .await?;
            println!("已恢复 {pack_id}");
        }
        IndustryCmd::Bind {
            pack_id,
            project,
            author,
        } => {
            let r = c
                .call(
                    "industry/bind",
                    json!({ "packId": pack_id, "projectId": project, "author": author.unwrap_or_else(|| "user".into()) }),
                    |_| {},
                )
                .await?;
            println!(
                "项目 {} 已绑定 {}",
                r["projectId"].as_str().unwrap_or(""),
                r["packId"].as_str().unwrap_or(""),
            );
        }
        IndustryCmd::Unbind { project, author } => {
            let r = c
                .call(
                    "industry/unbind",
                    json!({ "projectId": project, "author": author.unwrap_or_else(|| "user".into()) }),
                    |_| {},
                )
                .await?;
            println!(
                "项目 {} 已解绑行业包",
                r["projectId"].as_str().unwrap_or("")
            );
        }
        IndustryCmd::Import {
            file,
            confirm,
            author,
        } => {
            let parsed = read_json_file(&file)?;
            let packs = match parsed {
                serde_json::Value::Array(v) => v,
                other => vec![other],
            };
            let r = c
                .call(
                    "industry/import",
                    json!({
                        "packs": packs,
                        "confirm": confirm,
                        "author": author.unwrap_or_else(|| "user".into()),
                    }),
                    |_| {},
                )
                .await?;
            let rep = &r["report"];
            println!(
                "校验：总 {} · 新增 {} · 草稿 {} · 无效 {} · 无变化 {}",
                rep["total"].as_i64().unwrap_or(0),
                rep["new_count"].as_i64().unwrap_or(0),
                rep["draft_count"].as_i64().unwrap_or(0),
                rep["invalid_count"].as_i64().unwrap_or(0),
                rep["unchanged_count"].as_i64().unwrap_or(0),
            );
            for item in rep["items"].as_array().cloned().unwrap_or_default() {
                println!(
                    "  [{}] {} · {}{}",
                    item["outcome"].as_str().unwrap_or(""),
                    item["id"].as_str().unwrap_or(""),
                    item["name"].as_str().unwrap_or(""),
                    item["reason"]
                        .as_str()
                        .map(|r| format!(" · {r}"))
                        .unwrap_or_default(),
                );
            }
            if !r["applied"].is_null() {
                let a = &r["applied"];
                println!(
                    "已导入：新增 {} · 草稿 {} · 无变化 {} · 无效 {}",
                    a["added"].as_i64().unwrap_or(0),
                    a["drafted"].as_i64().unwrap_or(0),
                    a["unchanged"].as_i64().unwrap_or(0),
                    a["invalid"].as_i64().unwrap_or(0),
                );
            } else {
                println!("（预览模式；加 --confirm 执行导入）");
            }
        }
        IndustryCmd::Scan {
            dir,
            confirm,
            author,
        } => {
            let r = c
                .call(
                    "industry/scan",
                    json!({
                        "dir": dir,
                        "confirm": confirm,
                        "author": author.unwrap_or_else(|| "user".into()),
                    }),
                    |_| {},
                )
                .await?;
            let rep = &r["report"];
            println!(
                "目录 {}：{} 个 JSON 文件 · {} 个包（新增 {} / 草稿 {} / 无变化 {} / 无效 {}）",
                rep["dir"].as_str().unwrap_or(""),
                rep["files"].as_i64().unwrap_or(0),
                rep["packs"].as_i64().unwrap_or(0),
                rep["new_count"].as_i64().unwrap_or(0),
                rep["draft_count"].as_i64().unwrap_or(0),
                rep["unchanged_count"].as_i64().unwrap_or(0),
                rep["invalid_count"].as_i64().unwrap_or(0),
            );
            for err in rep["errors"].as_array().cloned().unwrap_or_default() {
                println!("  ! {}", err.as_str().unwrap_or(""));
            }
            for item in rep["items"].as_array().cloned().unwrap_or_default() {
                println!(
                    "  [{}] {} · {}{}（{}）",
                    item["outcome"].as_str().unwrap_or(""),
                    item["id"].as_str().unwrap_or(""),
                    item["name"].as_str().unwrap_or(""),
                    item["reason"]
                        .as_str()
                        .map(|r| format!(" · {r}"))
                        .unwrap_or_default(),
                    item["path"].as_str().unwrap_or(""),
                );
            }
            if !r["applied"].is_null() {
                let a = &r["applied"];
                println!(
                    "已导入：新增 {} · 草稿 {} · 无变化 {} · 无效 {}",
                    a["added"].as_i64().unwrap_or(0),
                    a["drafted"].as_i64().unwrap_or(0),
                    a["unchanged"].as_i64().unwrap_or(0),
                    a["invalid"].as_i64().unwrap_or(0),
                );
            } else {
                println!("（预览模式；加 --confirm 执行导入）");
            }
        }
        IndustryCmd::Export { out } => {
            let r = c.call("industry/export", json!({}), |_| {}).await?;
            let text = serde_json::to_string_pretty(&r["packs"])?;
            match out {
                Some(path) => {
                    std::fs::write(&path, format!("{text}\n"))
                        .map_err(|e| anyhow!("写入 {path} 失败：{e}"))?;
                    println!("已导出到 {path}");
                }
                None => println!("{text}"),
            }
        }
        _ => return Err(anyhow!("未处理的子命令")),
    }
    Ok(())
}
