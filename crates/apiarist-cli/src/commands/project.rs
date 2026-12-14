//! CLI 命令：project。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn project_cmd(cmd: ProjectCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        ProjectCmd::List => {
            let r = c.call("project/list", json!({}), |_| {}).await?;
            let active = r["activeProjectId"].as_str().unwrap_or("");
            println!(
                "{:<40} {:<8} {:<8} {:<18} {:<6} 名称",
                "ID", "会话", "未终态编排", "行业", "rev"
            );
            for p in r["projects"].as_array().cloned().unwrap_or_default() {
                let id = p["id"].as_str().unwrap_or("");
                let mark = if id == active { "*" } else { " " };
                println!(
                    "{mark}{id:<39} {:<8} {:<12} {:<18} {:<6} {}",
                    p["session_count"].as_i64().unwrap_or(0),
                    p["open_scopes"].as_i64().unwrap_or(0),
                    p["industry"].as_str().unwrap_or("core-base"),
                    p["industry_rev"]
                        .as_i64()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "—".into()),
                    p["name"].as_str().unwrap_or(""),
                );
            }
        }
        ProjectCmd::New { name, root, pack } => {
            let r = c
                .call(
                    "project/create",
                    json!({ "name": name, "rootDir": root, "packId": pack }),
                    |_| {},
                )
                .await?;
            println!(
                "已创建项目 {}（{}）",
                r["project"]["id"].as_str().unwrap_or(""),
                r["project"]["name"].as_str().unwrap_or("")
            );
            let pack = r["project"]["industry"].as_str().unwrap_or("（未绑定）");
            let rev = r["project"]["industry_rev"].as_i64().unwrap_or(0);
            println!("行业包：{pack} rev{rev}");
        }
        ProjectCmd::Use { project_id } => {
            let r = c
                .call("project/select", json!({ "projectId": project_id }), |_| {})
                .await?;
            println!("当前项目：{}", r["activeProjectId"].as_str().unwrap_or(""));
        }
        ProjectCmd::Rename { project_id, name } => {
            c.call(
                "project/rename",
                json!({ "projectId": project_id, "name": name }),
                |_| {},
            )
            .await?;
            println!("已重命名");
        }
        ProjectCmd::Archive { project_id } => {
            let r = c
                .call(
                    "project/archive",
                    json!({ "projectId": project_id }),
                    |_| {},
                )
                .await?;
            println!(
                "已登记归档申请 {}，请在收件箱批准后执行（不移动源码目录）",
                r["item"]["id"].as_str().unwrap_or("")
            );
        }
        ProjectCmd::Delete { project_id } => {
            c.call("project/delete", json!({ "projectId": project_id }), |_| {})
                .await?;
            println!("已删除项目 {project_id}");
        }
    }
    Ok(())
}
