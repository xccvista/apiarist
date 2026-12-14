//! CLI 命令：task。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn task_cmd(c: &mut Client, cmd: TaskCmd) -> Result<()> {
    match cmd {
        TaskCmd::List { project, scope } => {
            let r = c
                .call(
                    "orchestration/task/list",
                    json!({ "projectId": project, "scopeId": scope }),
                    |_| {},
                )
                .await?;
            println!(
                "{:<38} {:<10} {:<5} {:<12} 标题",
                "ID", "状态", "EP", "看门狗"
            );
            for t in r["tasks"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<38} {:<10} {:<5} {:<12} {}",
                    t["id"].as_str().unwrap_or(""),
                    t["status"].as_str().unwrap_or(""),
                    t["epoch"].as_i64().unwrap_or(0),
                    t["watchdog"].as_str().unwrap_or(""),
                    t["title"].as_str().unwrap_or(""),
                );
            }
        }
        TaskCmd::New {
            scope_id,
            title,
            model,
            description,
        } => {
            let r = c
                .call(
                    "orchestration/task/create",
                    json!({
                        "scopeId": scope_id,
                        "title": title,
                        "model": model,
                        "description": description,
                    }),
                    |_| {},
                )
                .await?;
            println!(
                "已受理任务 {}（{}）—— 回执不等于完成",
                r["task"]["id"].as_str().unwrap_or(""),
                r["task"]["status"].as_str().unwrap_or("")
            );
        }
        TaskCmd::Heartbeat { task_id } => {
            let r = c
                .call(
                    "orchestration/task/heartbeat",
                    json!({ "taskId": task_id }),
                    |_| {},
                )
                .await?;
            println!("续租至 {}", r["leaseUntil"].as_i64().unwrap_or(0));
        }
        TaskCmd::Await { task_id } => {
            let r = c
                .call(
                    "orchestration/task/await",
                    json!({ "taskId": task_id }),
                    |_| {},
                )
                .await?;
            println!("状态：{}", r["status"].as_str().unwrap_or(""));
        }
        TaskCmd::Resume { task_id } => {
            let r = c
                .call(
                    "orchestration/task/resume",
                    json!({ "taskId": task_id }),
                    |_| {},
                )
                .await?;
            println!("状态：{}", r["status"].as_str().unwrap_or(""));
        }
        TaskCmd::Claim {
            task_id,
            claim,
            evidence,
        } => {
            let ev: Vec<serde_json::Value> = evidence
                .into_iter()
                .map(|note| json!({ "note": note }))
                .collect();
            let r = c
                .call(
                    "orchestration/task/claim",
                    json!({ "taskId": task_id, "claim": { "text": claim }, "evidence": ev }),
                    |_| {},
                )
                .await?;
            println!("{}", r["note"].as_str().unwrap_or("已提交"));
        }
        TaskCmd::Artifact {
            task_id,
            path,
            note,
        } => {
            let r = c
                .call(
                    "orchestration/task/artifact",
                    json!({ "taskId": task_id, "artifact": { "path": path, "note": note } }),
                    |_| {},
                )
                .await?;
            println!(
                "产物已登记；任务状态 {}",
                r["status"].as_str().unwrap_or("")
            );
        }
        TaskCmd::Cancel { task_id } => {
            let r = c
                .call(
                    "orchestration/task/cancel",
                    json!({ "taskId": task_id }),
                    |_| {},
                )
                .await?;
            println!("状态：{}", r["status"].as_str().unwrap_or(""));
        }
        TaskCmd::Retry { task_id } => {
            let r = c
                .call(
                    "orchestration/task/retry",
                    json!({ "taskId": task_id }),
                    |_| {},
                )
                .await?;
            println!(
                "已重试：epoch {}，状态 {}",
                r["task"]["epoch"].as_i64().unwrap_or(0),
                r["task"]["status"].as_str().unwrap_or("")
            );
        }
    }
    Ok(())
}
