//! CLI 命令：scope。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn scope_cmd(c: &mut Client, cmd: ScopeCmd) -> Result<()> {
    match cmd {
        ScopeCmd::List { project, all } => {
            let r = c
                .call(
                    "orchestration/scope/list",
                    json!({ "projectId": project, "includeDeleted": all }),
                    |_| {},
                )
                .await?;
            println!(
                "{:<38} {:<10} {:<6} {:<7} 名称",
                "ID", "状态", "任务", "终态"
            );
            for s in r["scopes"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<38} {:<10} {:<6} {:<7} {}",
                    s["id"].as_str().unwrap_or(""),
                    s["status"].as_str().unwrap_or(""),
                    s["task_total"].as_i64().unwrap_or(0),
                    s["task_terminal"].as_i64().unwrap_or(0),
                    s["name"].as_str().unwrap_or(""),
                );
            }
        }
        ScopeCmd::New {
            name,
            project,
            mode,
            join,
            max_tasks,
            concurrency,
            lease_ms,
            budget_ms,
            isolation,
        } => {
            let r = c
                .call(
                    "orchestration/scope/create",
                    json!({
                        "projectId": project,
                        "name": name,
                        "mode": mode,
                        "joinSemantics": join,
                        "maxTasks": max_tasks,
                        "concurrency": concurrency,
                        "budget": { "leaseMs": lease_ms, "budgetMs": budget_ms },
                        "isolation": isolation,
                    }),
                    |_| {},
                )
                .await?;
            println!(
                "已创建编排 {}（{}，隔离 {}）",
                r["scope"]["id"].as_str().unwrap_or(""),
                r["scope"]["name"].as_str().unwrap_or(""),
                r["scope"]["isolation"].as_str().unwrap_or("")
            );
        }
        ScopeCmd::Pause { scope_id } => {
            let r = c
                .call(
                    "orchestration/scope/pause",
                    json!({ "scopeId": scope_id }),
                    |_| {},
                )
                .await?;
            println!("已暂停：{}", r["status"].as_str().unwrap_or(""));
        }
        ScopeCmd::Resume { scope_id } => {
            let r = c
                .call(
                    "orchestration/scope/resume",
                    json!({ "scopeId": scope_id }),
                    |_| {},
                )
                .await?;
            println!("已恢复：{}", r["status"].as_str().unwrap_or(""));
        }
        ScopeCmd::Stop { scope_id } => {
            let r = c
                .call(
                    "orchestration/scope/stop",
                    json!({ "scopeId": scope_id }),
                    |_| {},
                )
                .await?;
            println!("已停止：{}", r["status"].as_str().unwrap_or(""));
        }
        ScopeCmd::Delete { scope_id } => {
            let r = c
                .call(
                    "orchestration/scope/delete",
                    json!({ "scopeId": scope_id }),
                    |_| {},
                )
                .await?;
            println!("已删除：{}", r["status"].as_str().unwrap_or(""));
        }
    }
    Ok(())
}
