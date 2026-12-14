//! CLI 命令：orch。

use anyhow::{anyhow, Result};
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;
use crate::commands::*;
use crate::render::{render_events, render_orch_status, render_roles_list};

pub(crate) async fn orch_cmd(cmd: OrchCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        OrchCmd::Status { project } => {
            let r = c
                .call(
                    "orchestration/status",
                    json!({ "projectId": project }),
                    |_| {},
                )
                .await?;
            print!("{}", render_orch_status(&r));
        }
        OrchCmd::Events { project, limit } => {
            let r = c
                .call(
                    "orchestration/event/list",
                    json!({ "projectId": project, "limit": limit }),
                    |_| {},
                )
                .await?;
            print!("{}", render_events(&r["events"]));
        }
        OrchCmd::Reset { project, yes } => {
            if !yes {
                return Err(anyhow!("重置会清空当前项目的编排账本；请加 --yes 确认"));
            }
            c.call(
                "orchestration/reset",
                json!({ "projectId": project, "confirm": true }),
                |_| {},
            )
            .await?;
            println!("已重置编排账本");
        }
        OrchCmd::Scope { cmd } => scope_cmd(&mut c, cmd).await?,
        OrchCmd::Task { cmd } => task_cmd(&mut c, cmd).await?,
        OrchCmd::Roles { cmd } => roles_cmd(&mut c, cmd).await?,
        OrchCmd::Export { project, output } => {
            let r = c
                .call(
                    "orchestration/export",
                    json!({ "projectId": project }),
                    |_| {},
                )
                .await?;
            let text = serde_json::to_string_pretty(&r)?;
            match output {
                Some(path) => {
                    std::fs::write(&path, &text)?;
                    println!(
                        "已导出 {} 个 Scope / {} 个任务 / {} 条事件 → {path}",
                        r["scopes"].as_array().map(|a| a.len()).unwrap_or(0),
                        r["tasks"].as_array().map(|a| a.len()).unwrap_or(0),
                        r["events"].as_array().map(|a| a.len()).unwrap_or(0),
                    );
                }
                None => println!("{text}"),
            }
        }
        OrchCmd::Chaos { kind, project } => {
            let r = c
                .call(
                    "orchestration/chaos",
                    json!({ "projectId": project, "kind": kind }),
                    |_| {},
                )
                .await?;
            println!(
                "混沌 {}：影响 {} 个任务",
                r["kind"].as_str().unwrap_or(""),
                r["affected"].as_i64().unwrap_or(0)
            );
        }
        OrchCmd::ChaosReplay { project } => {
            let r = c
                .call(
                    "orchestration/chaos/replay",
                    json!({ "projectId": project }),
                    |_| {},
                )
                .await?;
            let replayed = r["replayed"].as_array().cloned().unwrap_or_default();
            if replayed.is_empty() {
                println!("该项目没有可回放的混沌记录");
            }
            for item in replayed {
                println!(
                    "回放 {}：影响 {} 个任务",
                    item["kind"].as_str().unwrap_or(""),
                    item["affected"].as_i64().unwrap_or(0)
                );
            }
        }
    }
    Ok(())
}

/// orch roles：角色绑定（orch.roleBindings）读写（缺口 #10）。
async fn roles_cmd(c: &mut Client, cmd: RolesCmd) -> Result<()> {
    match cmd {
        RolesCmd::List => {
            let r = c.call("orchestration/roles/get", json!({}), |_| {}).await?;
            print!("{}", render_roles_list(&r["roles"]));
        }
        RolesCmd::Set { file, author } => {
            let text =
                std::fs::read_to_string(&file).map_err(|e| anyhow!("读取 {file} 失败：{e}"))?;
            let bindings: serde_json::Value = serde_json::from_str(&text)
                .map_err(|e| anyhow!("解析 {file} 失败（须为角色绑定 JSON）：{e}"))?;
            let r = c
                .call(
                    "orchestration/roles/set",
                    json!({ "bindings": bindings, "author": author }),
                    |_| {},
                )
                .await?;
            let n = r["roles"].as_array().map(|a| a.len()).unwrap_or(0);
            println!("已替换角色绑定（{n} 个角色）");
        }
    }
    Ok(())
}
