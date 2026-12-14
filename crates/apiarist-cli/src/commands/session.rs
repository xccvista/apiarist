//! CLI 命令：session。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn session_cmd(cmd: SessionCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        SessionCmd::New { dir } => {
            let params = match dir {
                Some(d) => json!({ "workingDir": d }),
                None => json!({}),
            };
            let r = c.call("session/new", params, |_| {}).await?;
            println!("{}", r["sessionId"].as_str().unwrap_or(""));
            if let Some(wd) = r["session"]["working_dir"].as_str() {
                println!("工作目录：{wd}");
            }
            // 预检结果（模型 / 上下文）随 session/new 返回，这里展示便于排查
            if let Some(checks) = r.get("checks") {
                let m = &checks["model"];
                let ctx = &checks["context"];
                println!(
                    "[模型] {} —— {}",
                    m["detail"].as_str().unwrap_or("（无）"),
                    m["source"].as_str().unwrap_or("")
                );
                println!("[上下文] {}", ctx["detail"].as_str().unwrap_or("（无）"));
            }
        }
        SessionCmd::List => {
            let r = c.call("session/list", json!({}), |_| {}).await?;
            let sessions = r["sessions"].as_array().cloned().unwrap_or_default();
            if sessions.is_empty() {
                println!("（暂无会话）");
                return Ok(());
            }
            println!(
                "{:<38} {:<8} {:<6} {:<20} 工作目录",
                "ID", "状态", "消息", "名称"
            );
            for s in sessions {
                let id = s["id"].as_str().unwrap_or("");
                let status = s["status"].as_str().unwrap_or("");
                let count = s["message_count"].as_i64().unwrap_or(0);
                let name = s["name"].as_str().unwrap_or("");
                let wd = s["working_dir"].as_str().unwrap_or("（未绑定）");
                println!("{id:<38} {status:<8} {count:<6} {name:<20} {wd}");
            }
        }
        SessionCmd::Workspace { session_id, dir } => match dir {
            Some(d) => {
                let r = c
                    .call(
                        "_apiarist/session/workspace",
                        json!({ "sessionId": session_id, "workingDir": d }),
                        |_| {},
                    )
                    .await?;
                println!("已改绑：{}", r["workingDir"].as_str().unwrap_or(""));
            }
            None => {
                let r = c
                    .call("session/load", json!({ "sessionId": session_id }), |_| {})
                    .await?;
                println!(
                    "工作目录：{}",
                    r["session"]["working_dir"]
                        .as_str()
                        .unwrap_or("（未绑定，首次对话时自动分配）")
                );
            }
        },
        SessionCmd::Show { session_id } => {
            let r = c
                .call("session/load", json!({ "sessionId": session_id }), |_| {})
                .await?;
            let sess = &r["session"];
            println!(
                "会话 {} | 状态 {} | 模型 {} | 消息 {} | 工作目录 {}",
                sess["id"].as_str().unwrap_or(""),
                sess["status"].as_str().unwrap_or(""),
                sess["model"].as_str().unwrap_or("-"),
                sess["message_count"].as_i64().unwrap_or(0),
                sess["working_dir"].as_str().unwrap_or("（未绑定）"),
            );
            // 工具调用契约档位与**实际生效**的思考强度：档位可能改写用户选择，
            // 不显示实际值等于误导。
            if let Ok(p) = c
                .call(
                    "session/profile",
                    json!({ "sessionId": session_id }),
                    |_| {},
                )
                .await
            {
                if p.get("ok").and_then(|v| v.as_bool()) == Some(true) {
                    let eff = p
                        .get("effortEffective")
                        .and_then(|v| v.as_str())
                        .unwrap_or("默认");
                    let req = p.get("effortRequested").and_then(|v| v.as_str());
                    let eff_txt = match req {
                        Some(q) if q != eff => format!("{eff}（请求 {q} → 实际 {eff}）"),
                        _ => eff.to_string(),
                    };
                    println!(
                        "工具档位 {} | 思考强度 {} | max_tokens {}",
                        p.get("profile").and_then(|v| v.as_str()).unwrap_or("-"),
                        eff_txt,
                        p.get("maxTokens").and_then(|v| v.as_i64()).unwrap_or(0),
                    );
                    if let Some(note) = p.get("note").and_then(|v| v.as_str()) {
                        if !note.is_empty() {
                            println!("提示：{note}");
                        }
                    }
                }
            }
            println!("---");
            for m in r["messages"].as_array().cloned().unwrap_or_default() {
                println!(
                    "[{}] {}: {}",
                    m["created_at"].as_str().unwrap_or(""),
                    m["role"].as_str().unwrap_or(""),
                    m["content"].as_str().unwrap_or("")
                );
            }
        }
        SessionCmd::Close { session_id } => {
            let r = c
                .call("session/close", json!({ "sessionId": session_id }), |_| {})
                .await?;
            println!("已结束：{}", r["ok"].as_bool().unwrap_or(false));
        }
        SessionCmd::Reopen { session_id } => {
            let r = c
                .call("session/reopen", json!({ "sessionId": session_id }), |_| {})
                .await?;
            println!("已恢复：{}", r["status"].as_str().unwrap_or("active"));
        }
        SessionCmd::Delete { session_id } => {
            let r = c
                .call("session/delete", json!({ "sessionId": session_id }), |_| {})
                .await?;
            println!("已删除：{}", r["ok"].as_bool().unwrap_or(false));
        }
        SessionCmd::Cancel { session_id } => {
            let r = c
                .call("session/cancel", json!({ "sessionId": session_id }), |_| {})
                .await?;
            println!(
                "已请求停止（活跃轮：{}）",
                r["active"].as_bool().unwrap_or(false)
            );
        }
        SessionCmd::Rename { session_id, name } => {
            c.call(
                "_apiarist/session/rename",
                json!({ "sessionId": session_id, "name": name }),
                |_| {},
            )
            .await?;
            println!("已重命名");
        }
    }
    Ok(())
}
