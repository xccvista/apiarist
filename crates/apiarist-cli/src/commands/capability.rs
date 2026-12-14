//! CLI 命令：capability。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;
use crate::commands::*;

pub(crate) async fn capability_cmd(cmd: CapabilityCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        CapabilityCmd::List { kind, all } => {
            let r = c
                .call(
                    "capability/list",
                    json!({ "kind": kind, "includeDisabled": all }),
                    |_| {},
                )
                .await?;
            println!(
                "{:<8} {:<20} {:<8} {:<6} {:<10} 名称",
                "类型", "ID", "版本", "启用", "来源"
            );
            for cap in r["capabilities"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<8} {:<20} {:<8} {:<6} {:<10} {}",
                    cap["kind"].as_str().unwrap_or(""),
                    cap["id"].as_str().unwrap_or(""),
                    cap["version"].as_str().unwrap_or("—"),
                    if cap["enabled"].as_bool().unwrap_or(false) {
                        "是"
                    } else {
                        "否"
                    },
                    cap["source"].as_str().unwrap_or(""),
                    cap["name"].as_str().unwrap_or(""),
                );
            }
        }
        CapabilityCmd::Show { kind, id, activate } => {
            let r = c
                .call(
                    "capability/get",
                    json!({ "kind": kind, "id": id, "activate": activate }),
                    |_| {},
                )
                .await?;
            let cap = &r["capability"];
            println!(
                "{}（{}/{}）· 版本 {} · 启用 {} · 状态 {}",
                cap["name"].as_str().unwrap_or(""),
                cap["kind"].as_str().unwrap_or(""),
                cap["id"].as_str().unwrap_or(""),
                cap["version"].as_str().unwrap_or("—"),
                cap["enabled"].as_bool().unwrap_or(false),
                cap["status"].as_str().unwrap_or(""),
            );
            println!(
                "  来源 {} · scope {} · 触发词 {} · 激活 {} 次",
                cap["source"].as_str().unwrap_or(""),
                cap["scope"].as_str().unwrap_or(""),
                cap["triggers"]
                    .as_array()
                    .map(|a| a
                        .iter()
                        .filter_map(|v| v.as_str())
                        .collect::<Vec<_>>()
                        .join(", "))
                    .unwrap_or_default(),
                cap["activation_count"].as_i64().unwrap_or(0),
            );
            println!(
                "  manifest：{}",
                serde_json::to_string_pretty(&r["manifest"])?
            );
            if let Some(skill) = r.get("skill").filter(|s| !s.is_null()) {
                println!("  SKILL.md：{}", skill["path"].as_str().unwrap_or("—"));
                let files = skill["files"]
                    .as_array()
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                println!("  附件：{}", if files.is_empty() { "—" } else { &files });
                println!("{}", skill["content"].as_str().unwrap_or(""));
            }
        }
        CapabilityCmd::Add {
            kind,
            id,
            name,
            file,
            version,
            description,
            triggers,
            scope,
            project,
            source,
        } => {
            let manifest = read_json_file(&file)?;
            let triggers: Vec<String> = triggers
                .map(|t| {
                    t.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            let r = c
                .call(
                    "capability/register",
                    json!({
                        "kind": kind,
                        "id": id,
                        "name": name,
                        "version": version,
                        "description": description,
                        "triggers": triggers,
                        "scope": scope,
                        "projectId": project,
                        "source": source,
                        "manifest": manifest,
                    }),
                    |_| {},
                )
                .await?;
            println!(
                "已登记 {}（{}）· 默认停用；用 capability enable 显式启用",
                r["capability"]["id"].as_str().unwrap_or(""),
                r["capability"]["kind"].as_str().unwrap_or(""),
            );
        }
        CapabilityCmd::Enable { kind, id, disable } => {
            let r = c
                .call(
                    "capability/enable",
                    json!({ "kind": kind, "id": id, "enabled": !disable }),
                    |_| {},
                )
                .await?;
            println!(
                "{} → 启用 {}",
                r["capability"]["id"].as_str().unwrap_or(""),
                r["capability"]["enabled"].as_bool().unwrap_or(false)
            );
        }
        CapabilityCmd::Contributions { project } => {
            let r = c
                .call(
                    "capability/contributions",
                    json!({ "projectId": project }),
                    |_| {},
                )
                .await?;
            let commands = r["commands"].as_array().cloned().unwrap_or_default();
            let views = r["views"].as_array().cloned().unwrap_or_default();
            println!("命令贡献（{}）", commands.len());
            for cmd in &commands {
                // 执行体：Skill 用 SKILL.md，插件用 manifest.prompt；都没有则只能发现、不能执行。
                let body = if cmd["kind"].as_str() == Some("skill") {
                    "SKILL.md"
                } else if cmd["prompt"].as_str().is_some() {
                    "prompt"
                } else {
                    "—"
                };
                println!(
                    "  /{:<20} {:<6} {:<10} {:<10} {}",
                    cmd["slug"].as_str().unwrap_or(""),
                    cmd["kind"].as_str().unwrap_or(""),
                    cmd["risk"].as_str().unwrap_or(""),
                    body,
                    cmd["title"].as_str().unwrap_or(""),
                );
            }
            println!("视图贡献（{}）", views.len());
            for view in &views {
                println!(
                    "  {:<20} {:<20} {}",
                    view["slot"].as_str().unwrap_or(""),
                    view["view"].as_str().unwrap_or(""),
                    view["title"].as_str().unwrap_or(""),
                );
            }
            let problems = r["problems"].as_array().cloned().unwrap_or_default();
            if !problems.is_empty() {
                println!("装配告警（{}）", problems.len());
                for p in problems {
                    if let Some(s) = p.as_str() {
                        println!("  - {s}");
                    }
                }
            }
        }
    }
    Ok(())
}
