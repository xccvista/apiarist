//! CLI 命令：knowledge 规格与来源域（spec 列表/新建、source 增改、snapshot、lock、summary）。

use anyhow::Result;
use apiarist_core::client::Client;
use serde_json::json;

use crate::args::*;
use crate::commands::*;

pub(crate) async fn knowledge_cmd(cmd: KnowledgeCmd) -> Result<()> {
    let mut c = Client::connect().await?;
    match cmd {
        KnowledgeCmd::Summary { project } => {
            let r = c
                .call("knowledge/summary", json!({ "projectId": project }), |_| {})
                .await?;
            let s = &r["summary"];
            println!(
                "账本水位 seq {} | 源文档 {}（未派生 {}） | 生效快照 {} | 已撤销 {} | 待裁定 {}",
                s["max_seq"].as_i64().unwrap_or(0),
                s["source_count"].as_i64().unwrap_or(0),
                s["dirty_count"].as_i64().unwrap_or(0),
                s["locked_count"].as_i64().unwrap_or(0),
                s["revoked_count"].as_i64().unwrap_or(0),
                s["pending_count"].as_i64().unwrap_or(0),
            );
            println!(
                "{:<38} {:<8} {:<8} {:<8} {:<10} 名称",
                "SPEC", "源文档", "未派生", "生效seq", "撤销"
            );
            for sp in s["specs"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<38} {:<8} {:<8} {:<8} {:<10} {}",
                    sp["id"].as_str().unwrap_or(""),
                    sp["source_count"].as_i64().unwrap_or(0),
                    sp["dirty_count"].as_i64().unwrap_or(0),
                    sp["locked_seq"]
                        .as_i64()
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "-".into()),
                    sp["revoked_count"].as_i64().unwrap_or(0),
                    sp["name"].as_str().unwrap_or(""),
                );
            }
        }
        KnowledgeCmd::SpecList { project } => {
            let r = c
                .call(
                    "knowledge/spec/list",
                    json!({ "projectId": project }),
                    |_| {},
                )
                .await?;
            println!("{:<38} {:<8} 名称", "ID", "状态");
            for sp in r["specs"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<38} {:<8} {}",
                    sp["id"].as_str().unwrap_or(""),
                    sp["status"].as_str().unwrap_or(""),
                    sp["name"].as_str().unwrap_or(""),
                );
            }
        }
        KnowledgeCmd::SpecNew { name, project } => {
            let r = c
                .call(
                    "knowledge/spec/create",
                    json!({ "projectId": project, "name": name }),
                    |_| {},
                )
                .await?;
            println!(
                "已创建需求 {}（{}）",
                r["spec"]["id"].as_str().unwrap_or(""),
                r["spec"]["name"].as_str().unwrap_or("")
            );
        }
        KnowledgeCmd::Sources { spec_id } => {
            let r = c
                .call(
                    "knowledge/source/list",
                    json!({ "specId": spec_id }),
                    |_| {},
                )
                .await?;
            println!("{:<38} {:<8} {:<10} 名称", "SOURCE", "未派生", "hash");
            for s in r["sources"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<38} {:<8} {:<10} {}",
                    s["id"].as_str().unwrap_or(""),
                    if s["dirty"].as_bool().unwrap_or(false) {
                        "yes"
                    } else {
                        "no"
                    },
                    s["content_hash"]
                        .as_str()
                        .map(|h| h.chars().take(10).collect::<String>())
                        .unwrap_or_default(),
                    s["name"].as_str().unwrap_or(""),
                );
            }
        }
        KnowledgeCmd::SourceAdd {
            spec_id,
            name,
            path,
            body,
            body_file,
        } => {
            let body = body_arg(body, body_file)?;
            let r = c
                .call(
                    "knowledge/source/create",
                    json!({ "specId": spec_id, "name": name, "path": path, "body": body }),
                    |_| {},
                )
                .await?;
            println!(
                "已添加源文档 {}（{}）",
                r["source"]["id"].as_str().unwrap_or(""),
                r["source"]["name"].as_str().unwrap_or("")
            );
        }
        KnowledgeCmd::SourceEdit {
            source_id,
            body,
            body_file,
        } => {
            let body = body_arg(body, body_file)?;
            let r = c
                .call(
                    "knowledge/source/update",
                    json!({ "sourceId": source_id, "body": body }),
                    |_| {},
                )
                .await?;
            println!(
                "已保存工作副本（未派生改动：{}）；快照未被修改",
                if r["source"]["dirty"].as_bool().unwrap_or(false) {
                    "是"
                } else {
                    "否"
                }
            );
        }
        KnowledgeCmd::Snapshots { spec_id } => {
            let r = c
                .call(
                    "knowledge/snapshot/list",
                    json!({ "specId": spec_id }),
                    |_| {},
                )
                .await?;
            println!(
                "{:<38} {:<4} {:<12} {:<6} {:<10} 备注",
                "SNAPSHOT", "SEQ", "状态", "文档", "hash"
            );
            for s in r["snapshots"].as_array().cloned().unwrap_or_default() {
                println!(
                    "{:<38} {:<4} {:<12} {:<6} {:<10} {}",
                    s["id"].as_str().unwrap_or(""),
                    s["seq"].as_i64().unwrap_or(0),
                    s["status"].as_str().unwrap_or(""),
                    s["doc_count"].as_i64().unwrap_or(0),
                    s["content_hash"]
                        .as_str()
                        .map(|h| h.chars().take(10).collect::<String>())
                        .unwrap_or_default(),
                    s["note"].as_str().unwrap_or(""),
                );
            }
        }
        KnowledgeCmd::Lock {
            spec_id,
            note,
            author,
            regenerate,
        } => {
            let r = c
                .call(
                    "knowledge/snapshot/lock",
                    json!({
                        "specId": spec_id,
                        "note": note,
                        "author": author,
                        "regenerate": regenerate,
                    }),
                    |_| {},
                )
                .await?;
            let s = &r["snapshot"];
            println!(
                "已{}快照 seq {}（{}）· 文档 {} · hash {}",
                if regenerate {
                    "重新派生"
                } else {
                    "锁定派生"
                },
                s["seq"].as_i64().unwrap_or(0),
                s["status"].as_str().unwrap_or(""),
                s["doc_count"].as_i64().unwrap_or(0),
                s["content_hash"].as_str().unwrap_or(""),
            );
        }
        other => return knowledge_cmd_card(&mut c, other).await,
    }
    Ok(())
}
