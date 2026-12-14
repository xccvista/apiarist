//! CLI 命令：schedule。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn schedule_cmd(cmd: ScheduleCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        ScheduleCmd::List { project } => {
            let r = c
                .call(
                    "orchestration/schedule/list",
                    json!({ "projectId": project }),
                    |_| {},
                )
                .await?;
            println!(
                "{:<38} {:<10} {:<20} {:<16} {:<18} cron",
                "ID", "启用", "名称", "包@修订", "下一次"
            );
            for s in r["schedules"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<38} {:<10} {:<20} {:<16} {:<18} {}",
                    s["id"].as_str().unwrap_or(""),
                    if s["enabled"].as_bool().unwrap_or(false) {
                        "是"
                    } else {
                        "否"
                    },
                    s["name"].as_str().unwrap_or(""),
                    format!(
                        "{}@{}",
                        s["pack_id"].as_str().unwrap_or("—"),
                        s["pack_rev"].as_str().unwrap_or("")
                    ),
                    s["next_run_at"]
                        .as_i64()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "—".into()),
                    s["cron"].as_str().unwrap_or(""),
                );
            }
            println!("\n{}", r["cronHint"].as_str().unwrap_or(""));
        }
        ScheduleCmd::Create {
            name,
            flow,
            pack,
            cron,
            output,
            project,
        } => {
            let r = c
                .call(
                    "orchestration/schedule/create",
                    json!({
                        "projectId": project,
                        "packId": pack,
                        "flow": flow,
                        "name": name,
                        "cron": cron,
                        "output": output,
                    }),
                    |_| {},
                )
                .await?;
            println!(
                "已创建定时 {}（下一次 {}）",
                r["schedule"]["id"].as_str().unwrap_or(""),
                r["schedule"]["next_run_at"]
                    .as_i64()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "—".into()),
            );
        }
        ScheduleCmd::Enable { schedule_id } => {
            let r = c
                .call(
                    "orchestration/schedule/toggle",
                    json!({ "scheduleId": schedule_id, "enabled": true }),
                    |_| {},
                )
                .await?;
            println!(
                "已启用，下一次 {}",
                r["schedule"]["next_run_at"]
                    .as_i64()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "—".into()),
            );
        }
        ScheduleCmd::Disable { schedule_id } => {
            let r = c
                .call(
                    "orchestration/schedule/toggle",
                    json!({ "scheduleId": schedule_id, "enabled": false }),
                    |_| {},
                )
                .await?;
            println!(
                "已登记停用申请 {}，请在收件箱批准",
                r["item"]["id"].as_str().unwrap_or("")
            );
        }
        ScheduleCmd::Delete { schedule_id } => {
            let r = c
                .call(
                    "orchestration/schedule/delete",
                    json!({ "scheduleId": schedule_id }),
                    |_| {},
                )
                .await?;
            println!(
                "已登记删除申请 {}，请在收件箱批准",
                r["item"]["id"].as_str().unwrap_or("")
            );
        }
        ScheduleCmd::Run { schedule_id } => {
            let r = c
                .call(
                    "orchestration/schedule/run",
                    json!({ "scheduleId": schedule_id }),
                    |_| {},
                )
                .await?;
            println!("已发起编排 scope {}", r["scopeId"].as_str().unwrap_or(""));
        }
        ScheduleCmd::Edit {
            schedule_id,
            name,
            flow,
            cron,
            output,
        } => {
            let mut params = json!({ "scheduleId": schedule_id });
            if let Some(v) = name {
                params["name"] = json!(v);
            }
            if let Some(v) = flow {
                params["flow"] = json!(v);
            }
            if let Some(v) = cron {
                params["cron"] = json!(v);
            }
            if let Some(v) = output {
                params["output"] = if v.is_empty() { json!(null) } else { json!(v) };
            }
            let r = c
                .call("orchestration/schedule/update", params, |_| {})
                .await?;
            println!(
                "已更新定时 {}（包 {} · 修订 {} · 下一次 {}）",
                r["schedule"]["id"].as_str().unwrap_or(""),
                r["schedule"]["pack_id"].as_str().unwrap_or("—"),
                r["schedule"]["pack_rev"].as_str().unwrap_or(""),
                r["schedule"]["next_run_at"]
                    .as_i64()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "—".into()),
            );
        }
        ScheduleCmd::Tick { now } => {
            let r = c
                .call("orchestration/schedule/tick", json!({ "now": now }), |_| {})
                .await?;
            let rep = &r["report"];
            println!(
                "到期 {} · 触发 {} · 错误 {}",
                rep["due"].as_i64().unwrap_or(0),
                rep["triggered"].as_array().map(|a| a.len()).unwrap_or(0),
                rep["errors"].as_array().map(|a| a.len()).unwrap_or(0),
            );
            for t in rep["triggered"].as_array().cloned().unwrap_or_default() {
                println!(
                    "  {} → scope {}（下一次 {}）",
                    t["name"].as_str().unwrap_or(""),
                    t["scope_id"].as_str().unwrap_or(""),
                    t["next_run_at"]
                        .as_i64()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "—".into()),
                );
            }
            for e in rep["errors"].as_array().cloned().unwrap_or_default() {
                println!("  错误：{}", e.as_str().unwrap_or(""));
            }
        }
    }
    Ok(())
}
