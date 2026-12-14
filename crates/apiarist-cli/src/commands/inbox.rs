//! CLI 命令：inbox。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn inbox_cmd(cmd: InboxCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        InboxCmd::List {
            project,
            all,
            state,
            kind,
        } => {
            let r = c
                .call(
                    "inbox/list",
                    json!({
                        "projectId": project,
                        "allProjects": all,
                        "state": state,
                        "kind": kind,
                    }),
                    |_| {},
                )
                .await?;
            println!("待决 {}", r["pending"].as_i64().unwrap_or(0));
            for item in r["items"].as_array().cloned().unwrap_or_default() {
                let action = item["payload"]["action"].as_str().unwrap_or("");
                if action.is_empty() {
                    println!(
                        "{} [{}] {} · {} · {} · {}",
                        item["id"].as_str().unwrap_or(""),
                        item["state"].as_str().unwrap_or(""),
                        item["kind"].as_str().unwrap_or(""),
                        item["risk"].as_str().unwrap_or(""),
                        item["title"].as_str().unwrap_or(""),
                        item["reason"].as_str().unwrap_or(""),
                    );
                } else {
                    println!(
                        "{} [{}] {} · {} · {} · {} · 动作 {}",
                        item["id"].as_str().unwrap_or(""),
                        item["state"].as_str().unwrap_or(""),
                        item["kind"].as_str().unwrap_or(""),
                        item["risk"].as_str().unwrap_or(""),
                        item["title"].as_str().unwrap_or(""),
                        item["reason"].as_str().unwrap_or(""),
                        action,
                    );
                }
            }
        }
        InboxCmd::Count { project } => {
            let r = c
                .call("inbox/count", json!({ "projectId": project }), |_| {})
                .await?;
            println!("{}", r["pending"].as_i64().unwrap_or(0));
        }
        InboxCmd::Add {
            kind,
            title,
            reason,
            risk,
            project,
            session,
            source,
        } => {
            let r = c
                .call(
                    "inbox/add",
                    json!({
                        "kind": kind,
                        "title": title,
                        "reason": reason,
                        "risk": risk,
                        "projectId": project,
                        "sessionId": session,
                        "source": source,
                    }),
                    |_| {},
                )
                .await?;
            println!(
                "已登记收件箱条目 {}（{} / {}）",
                r["item"]["id"].as_str().unwrap_or(""),
                r["item"]["kind"].as_str().unwrap_or(""),
                r["item"]["state"].as_str().unwrap_or(""),
            );
        }
        InboxCmd::Decide { item_id, state } => {
            let r = c
                .call(
                    "inbox/decide",
                    json!({ "itemId": item_id, "state": state }),
                    |_| {},
                )
                .await?;
            println!(
                "裁定：{}（{}）",
                r["item"]["state"].as_str().unwrap_or(""),
                if r["ok"].as_bool().unwrap_or(false) {
                    "已写入"
                } else {
                    "条目不存在或非待决"
                },
            );
            if !r["effect"].is_null() {
                println!(
                    "副作用：{} · {}",
                    r["effect"]["action"].as_str().unwrap_or(""),
                    if r["effect"]["ok"].as_bool().unwrap_or(false) {
                        "已执行".to_string()
                    } else {
                        r["effect"]["error"]
                            .as_str()
                            .unwrap_or("失败（见审计）")
                            .to_string()
                    }
                );
            }
            if let Some(err) = r["error"].as_str() {
                println!("说明：{err}");
            }
        }
        InboxCmd::DecideBatch {
            ids,
            all,
            project,
            kind,
            state,
        } => {
            let r = c
                .call(
                    "inbox/decide_batch",
                    json!({
                        "ids": ids,
                        "allPending": all,
                        "projectId": project,
                        "kind": kind,
                        "state": state,
                    }),
                    |_| {},
                )
                .await?;
            println!("批量裁定完成：{} 条", r["decided"].as_i64().unwrap_or(0),);
            let effects = r["effects"].as_array().cloned().unwrap_or_default();
            if !effects.is_empty() {
                println!("批准后副作用 {} 条：", effects.len());
                for e in effects {
                    println!(
                        "  {} · {} · {}",
                        e["itemId"].as_str().unwrap_or(""),
                        e["action"].as_str().unwrap_or(""),
                        if e["ok"].as_bool().unwrap_or(false) {
                            "已执行"
                        } else {
                            e["error"].as_str().unwrap_or("失败")
                        }
                    );
                }
            }
            // 未执行的条目逐项回显（前置校验失败会保留 pending）。
            for item in r["items"].as_array().cloned().unwrap_or_default() {
                if !item["ok"].as_bool().unwrap_or(false) {
                    println!(
                        "  未执行 {} · {}",
                        item["itemId"].as_str().unwrap_or(""),
                        item["error"].as_str().unwrap_or("条目非待决"),
                    );
                }
            }
        }
    }
    Ok(())
}
