//! CLI 命令：asset。

use anyhow::{anyhow, Result};
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;

pub(crate) async fn asset_cmd(cmd: AssetCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        AssetCmd::List {
            project,
            state,
            kind,
            query,
            session,
        } => {
            let r = c
                .call(
                    "asset/list",
                    json!({
                        "projectId": project,
                        "state": state,
                        "kind": kind,
                        "query": query,
                        "sessionId": session,
                    }),
                    |_| {},
                )
                .await?;
            let s = &r["stats"];
            println!(
                "活跃 {}（scratch {} · artifact {}，{} 字节） | 冷归档 {}（{} 字节） | 回收区 {}（{} 字节） | 墓碑 {}",
                s["scratch"].as_i64().unwrap_or(0) + s["artifact"].as_i64().unwrap_or(0),
                s["scratch"].as_i64().unwrap_or(0),
                s["artifact"].as_i64().unwrap_or(0),
                s["active_bytes"].as_i64().unwrap_or(0),
                s["archived"].as_i64().unwrap_or(0),
                s["archived_bytes"].as_i64().unwrap_or(0),
                s["deleted"].as_i64().unwrap_or(0),
                s["trash_bytes"].as_i64().unwrap_or(0),
                s["tombstone"].as_i64().unwrap_or(0),
            );
            println!(
                "{:<38} {:<10} {:<8} {:<6} {:<10} 路径",
                "ID", "状态", "类型", "引用", "大小"
            );
            for a in r["assets"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<38} {:<10} {:<8} {:<6} {:<10} {}",
                    a["id"].as_str().unwrap_or(""),
                    a["state"].as_str().unwrap_or(""),
                    a["kind"].as_str().unwrap_or(""),
                    a["ref_count"].as_i64().unwrap_or(0),
                    a["size"].as_i64().unwrap_or(0),
                    a["path"].as_str().unwrap_or(""),
                );
            }
        }
        AssetCmd::Add {
            path,
            project,
            session,
            kind,
            purpose,
            artifact,
        } => {
            let r = c
                .call(
                    "asset/register",
                    json!({
                        "projectId": project,
                        "sessionId": session,
                        "path": path,
                        "kind": kind,
                        "purpose": purpose,
                        "preserve": artifact,
                    }),
                    |_| {},
                )
                .await?;
            let a = &r["asset"];
            println!(
                "已登记资产 {}（{}，{}）",
                a["id"].as_str().unwrap_or(""),
                a["state"].as_str().unwrap_or(""),
                a["path"].as_str().unwrap_or("")
            );
        }
        AssetCmd::Show { asset_id } => {
            let r = c
                .call("asset/get", json!({ "assetId": asset_id }), |_| {})
                .await?;
            let d = &r["detail"];
            let a = &d["asset"];
            println!("资产 {}", a["id"].as_str().unwrap_or(""));
            println!("  路径     {}", a["path"].as_str().unwrap_or(""));
            println!(
                "  状态     {} · 类型 {} · 大小 {} 字节 · 引用 {}",
                a["state"].as_str().unwrap_or(""),
                a["kind"].as_str().unwrap_or(""),
                a["size"].as_i64().unwrap_or(0),
                a["ref_count"].as_i64().unwrap_or(0),
            );
            println!("  目的     {}", a["purpose"].as_str().unwrap_or("—"));
            println!(
                "  来源会话 {}",
                a["session_id"].as_str().unwrap_or("（手动登记）")
            );
            println!(
                "  删除条件 {}",
                d["delete_condition"].as_str().unwrap_or("")
            );
            println!("  --- 引用信号 ---");
            for rf in d["refs"].as_array().cloned().unwrap_or_default() {
                println!(
                    "  {} · {} · {}",
                    rf["kind"].as_str().unwrap_or(""),
                    rf["ref_id"].as_str().unwrap_or(""),
                    rf["note"].as_str().unwrap_or("")
                );
            }
            println!("  --- 时间线 ---");
            for e in d["events"].as_array().cloned().unwrap_or_default() {
                println!(
                    "  {} · {}",
                    e["at"].as_i64().unwrap_or(0),
                    e["action"].as_str().unwrap_or("")
                );
            }
        }
        AssetCmd::Preserve { asset_id } => {
            let r = c
                .call("asset/preserve", json!({ "assetId": asset_id }), |_| {})
                .await?;
            println!("状态：{}", r["asset"]["state"].as_str().unwrap_or(""));
        }
        AssetCmd::Archive { asset_id } => {
            let r = c
                .call("asset/archive", json!({ "assetId": asset_id }), |_| {})
                .await?;
            println!("状态：{}", r["asset"]["state"].as_str().unwrap_or(""));
        }
        AssetCmd::Restore { asset_id } => {
            let r = c
                .call("asset/restore", json!({ "assetId": asset_id }), |_| {})
                .await?;
            println!(
                "状态：{} · 路径 {}",
                r["asset"]["state"].as_str().unwrap_or(""),
                r["asset"]["path"].as_str().unwrap_or("")
            );
        }
        AssetCmd::RequestDelete { asset_id } => {
            let r = c
                .call(
                    "asset/request-delete",
                    json!({ "assetId": asset_id }),
                    |_| {},
                )
                .await?;
            println!(
                "已登记删除申请 {}（{}，批准后执行）：{}",
                r["item"]["id"].as_str().unwrap_or(""),
                r["item"]["risk"].as_str().unwrap_or(""),
                r["item"]["title"].as_str().unwrap_or(""),
            );
        }
        AssetCmd::Delete { asset_id, force } => {
            let r = c
                .call(
                    "asset/delete",
                    json!({ "assetId": asset_id, "force": force }),
                    |_| {},
                )
                .await?;
            if force {
                println!(
                    "已软删除（审批已旁路，回收窗口至 {}）；可用 asset restore 回滚",
                    r["asset"]["purge_at"].as_i64().unwrap_or(0)
                );
            } else {
                println!(
                    "已登记删除申请 {}（批准后执行软删除）：{}",
                    r["item"]["id"].as_str().unwrap_or(""),
                    r["item"]["title"].as_str().unwrap_or(""),
                );
            }
        }
        AssetCmd::Purge { project } => {
            let r = c
                .call("asset/purge", json!({ "projectId": project }), |_| {})
                .await?;
            println!("已下沉 {} 项到墓碑", r["moved"].as_i64().unwrap_or(0));
        }
        AssetCmd::Clear { asset_id } => {
            let r = c
                .call("asset/clear", json!({ "assetId": asset_id }), |_| {})
                .await?;
            println!(
                "已物理清除（不可逆）；restorable = {}",
                r["asset"]["restorable"].as_bool().unwrap_or(true)
            );
        }
        AssetCmd::Ref {
            asset_id,
            kind,
            ref_id,
            note,
        } => {
            let r = c
                .call(
                    "asset/ref",
                    json!({ "assetId": asset_id, "kind": kind, "refId": ref_id, "note": note }),
                    |_| {},
                )
                .await?;
            match r["asset"].as_object() {
                Some(a) => println!(
                    "已登记引用；当前状态 {} · 引用 {}",
                    a["state"].as_str().unwrap_or(""),
                    a["ref_count"].as_i64().unwrap_or(0)
                ),
                None => println!("该引用已存在（不重复计数）"),
            }
        }
    }
    Ok(())
}

pub(crate) fn body_arg(body: Option<String>, body_file: Option<String>) -> Result<String> {
    match (body, body_file) {
        (Some(b), _) => Ok(b),
        (None, Some(path)) => {
            std::fs::read_to_string(&path).map_err(|e| anyhow!("读取 {path} 失败：{e}"))
        }
        (None, None) => Ok(String::new()),
    }
}
