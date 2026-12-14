//! CLI 命令：model。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn model_cmd(cmd: ModelCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        ModelCmd::Add {
            id,
            name,
            base_url,
            api_key,
            model,
            default,
        } => {
            let r = c
                .call(
                    "_apiarist/model/add",
                    json!({
                        "id": id,
                        "name": name,
                        "baseUrl": base_url,
                        "apiKey": api_key,
                        "models": model,
                        "makeDefault": default,
                    }),
                    |_| {},
                )
                .await?;
            println!("已保存端点：{}", r["endpoint"]["id"].as_str().unwrap_or(""));
        }
        ModelCmd::List => {
            let r = c.call("_apiarist/model/list", json!({}), |_| {}).await?;
            let list = r["endpoints"].as_array().cloned().unwrap_or_default();
            if list.is_empty() {
                println!("（暂无模型端点）");
                return Ok(());
            }
            for e in list {
                println!(
                    "{} | {} | {} | 默认={} | 模型={} | 密钥={}",
                    e["id"].as_str().unwrap_or(""),
                    e["name"].as_str().unwrap_or(""),
                    e["base_url"].as_str().unwrap_or(""),
                    e["is_default"].as_bool().unwrap_or(false),
                    e["models"]
                        .as_array()
                        .map(|a| a
                            .iter()
                            .filter_map(|m| m.as_str())
                            .collect::<Vec<_>>()
                            .join(","))
                        .unwrap_or_default(),
                    if e["api_key_ref"].is_null() {
                        "无"
                    } else {
                        "已存凭据库"
                    }
                );
            }
        }
        ModelCmd::Check { endpoint_id } => {
            // 省略端点 id 时取默认端点（列表按 is_default DESC 排序，首条即默认）。
            let target = match endpoint_id {
                Some(id) => id,
                None => {
                    let r = c.call("_apiarist/model/list", json!({}), |_| {}).await?;
                    r["endpoints"]
                        .as_array()
                        .and_then(|a| a.first())
                        .and_then(|e| e["id"].as_str())
                        .unwrap_or("")
                        .to_string()
                }
            };
            if target.is_empty() {
                eprintln!("没有可检查的模型端点：先 `apiarist model add ...` 或检查 apiarist.toml 的 [[provider]]");
                std::process::exit(1);
            }
            let r = c
                .call(
                    "_apiarist/model/check",
                    json!({ "endpointId": target }),
                    |_| {},
                )
                .await?;
            println!(
                "端点 {} | 连通={} | {} | 模型清单 {:?}",
                r["endpointId"].as_str().unwrap_or(&target),
                r["reachable"].as_bool().unwrap_or(false),
                r["detail"].as_str().unwrap_or(""),
                r["models"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|m| m.as_str()).collect::<Vec<_>>())
                    .unwrap_or_default()
            );
        }
        ModelCmd::Default { endpoint_id } => {
            c.call(
                "_apiarist/model/default",
                json!({ "endpointId": endpoint_id }),
                |_| {},
            )
            .await?;
            println!("已设为默认");
        }
        ModelCmd::Use {
            session,
            endpoint_id,
            model,
        } => {
            c.call(
                "_apiarist/model/use",
                json!({ "sessionId": session, "endpointId": endpoint_id, "model": model }),
                |_| {},
            )
            .await?;
            println!("已切换：{session} → {endpoint_id}/{model}");
        }
    }
    Ok(())
}

// 客户端实现已下沉到 `apiarist_core::client::Client`，与原生视图共用同一条通道的同一套代码。
