//! CLI 命令：project。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

mod intake;

pub(crate) async fn project_cmd(cmd: ProjectCmd) -> Result<()> {
    match cmd {
        ProjectCmd::Preview(PreviewArgs { root, files }) => preview(&root, &files),
        ProjectCmd::Intake(cmd) => intake::run(cmd).await,
        other => {
            let client = Client::connect().await?;
            remote_project(other, client).await
        }
    }
}

async fn remote_project(cmd: ProjectCmd, mut c: Client) -> Result<()> {
    match cmd {
        ProjectCmd::Preview(_) | ProjectCmd::Intake(_) => {
            anyhow::bail!("该操作由本地或专用分支处理")
        }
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
            if let Some(warn) = r["warn"].as_str().filter(|w| !w.is_empty()) {
                eprintln!("警告：项目已登记，请勿重复登记。目录初始化失败：{warn}");
            }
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

fn preview(root: &std::path::Path, files: &[String]) -> Result<()> {
    use apiarist_core::project_preview::Preview;

    let result = Preview::analyze(root, files)?;
    for (index, source) in result.sources().iter().enumerate() {
        println!(
            "{} {:?}  {} 字节  {} 行",
            index + 1,
            source.path,
            source.bytes,
            source.lines
        );
    }
    println!("输入要复核的编号，以空格分隔。回车跳过。仅复核，不保存或发布。");
    let mut input = String::new();
    std::io::stdin().read_line(&mut input)?;
    let selected = input
        .split_whitespace()
        .map(|s| {
            s.parse::<usize>()
                .map_err(|_| anyhow::anyhow!("无效来源编号"))
        })
        .collect::<Result<Vec<_>>>()?;
    // CLI 没有独立的动态权限来源：本次参数清单就是授权范围，该回调只重新确认
    // 选中项仍在清单内；接入项目级权限后由调用方替换为真实判断。
    let still_granted = |_: &std::path::Path, name: &str| files.iter().any(|f| f == name);
    let checked = result.recheck(&selected, still_granted)?;
    if checked.is_empty() {
        println!("已跳过，预览已丢弃");
    }
    for source in checked {
        println!("复核一致 {:?}，未验证内容正确性", source.path);
    }
    Ok(())
}
