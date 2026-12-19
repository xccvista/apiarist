//! CLI 项目接入确认：先本地只读盘点并选择，再连内核按快照复核写入。

use anyhow::{anyhow, ensure, Context, Result};
use apiarist_core::client::Client;
use apiarist_core::project_preview::Preview;
use serde_json::{json, Value};
use std::io::{self, Write};

use crate::args::{IntakePublishArgs, IntakeRetainArgs, ProjectIntakeCmd};

mod retract;
#[cfg(test)]
mod tests;

pub(super) async fn run(cmd: ProjectIntakeCmd) -> Result<()> {
    match cmd {
        ProjectIntakeCmd::Publish(args) => publish(args).await,
        ProjectIntakeCmd::RetainHistory(args) => retain_history(args).await,
        ProjectIntakeCmd::PendingHistory { project } => pending_history(project).await,
        ProjectIntakeCmd::RetractHistory { project } => retract::run(project).await,
    }
}

async fn pending_history(project: Option<String>) -> Result<()> {
    let params = match non_empty(project.as_deref()) {
        Some(id) => json!({ "projectId": id }),
        None => json!({}),
    };
    let mut client = Client::connect().await?;
    let response = client.call("project/intake/status", params, |_| {}).await?;
    let items = response["pendingHistory"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    if items.is_empty() {
        println!("暂无待复核历史");
        return Ok(());
    }
    println!("{:<10} {:<14} 说明", "提交", "保留时间(ms)");
    for item in items {
        let commit = item["commit"].as_str().unwrap_or("");
        let short: String = commit.chars().take(10).collect();
        println!(
            "{short:<10} {:<14} {}",
            item["retainedAt"].as_i64().unwrap_or(0),
            item["subject"].as_str().unwrap_or("")
        );
    }
    Ok(())
}

pub(super) async fn publish(args: IntakePublishArgs) -> Result<()> {
    let preview = Preview::analyze_scope(&args.root, &args.files, args.history)?;
    print_sources(&preview);
    if args.history {
        print_history(&preview);
    }
    let file_ids = parse_file_ids(
        &prompt("输入要保存的当前资料编号，以空格分隔。回车取消：")?,
        preview.sources().len(),
    )?;
    if file_ids.is_empty() {
        println!("已取消，未保存也未发布");
        return Ok(());
    }
    let history_ids = if args.history {
        parse_history_ids(
            &prompt("输入要保留的复核历史编号（如 H1 H2），回车不保留：")?,
            preview.history().len(),
        )?
    } else {
        Vec::new()
    };
    let mut params = json!({
        "root": root_text(&preview)?,
        "selectedFiles": file_claims(&preview, &file_ids)?,
        "selectedHistory": history_claims(&preview, &history_ids)?,
    });
    if let Some(project) = non_empty(args.project.as_deref()) {
        params["projectId"] = json!(project);
    }
    let mut client = Client::connect().await?;
    let response = client
        .call("project/intake/confirm", params, |_| {})
        .await?;
    let published = &response["published"];
    let release = published["release"]
        .as_str()
        .filter(|id| !id.is_empty())
        .context("内核未返回发布版本")?;
    if published["changed"].as_bool().unwrap_or(true) {
        println!("已保存当前资料并发布版本 {release}");
    } else {
        println!("当前资料未变化，沿用版本 {release}");
    }
    if !history_ids.is_empty() {
        println!(
            "已保留 {} 条历史为待复核（不会作为执行依据）",
            history_ids.len()
        );
    }
    Ok(())
}

pub(super) async fn retain_history(args: IntakeRetainArgs) -> Result<()> {
    let preview = Preview::analyze_scope(&args.root, &[], true)?;
    print_history(&preview);
    let history_ids = parse_history_ids(
        &prompt("输入要保留的复核历史编号（如 H1 H2），回车跳过：")?,
        preview.history().len(),
    )?;
    if history_ids.is_empty() {
        println!("已跳过，未保留历史");
        return Ok(());
    }
    let mut params = json!({
        "root": root_text(&preview)?,
        "selectedHistory": history_claims(&preview, &history_ids)?,
    });
    if let Some(project) = non_empty(args.project.as_deref()) {
        params["projectId"] = json!(project);
    }
    let mut client = Client::connect().await?;
    let response = client.call("project/intake/retain", params, |_| {}).await?;
    let count = response["entries"].as_array().map_or(0, Vec::len);
    println!("已保留 {count} 条历史为待复核，不会作为执行依据");
    Ok(())
}

fn prompt(text: &str) -> Result<String> {
    print!("{text}");
    io::stdout().flush().context("无法刷新提示")?;
    let mut line = String::new();
    io::stdin().read_line(&mut line).context("无法读取输入")?;
    Ok(line)
}

fn parse_file_ids(input: &str, max: usize) -> Result<Vec<usize>> {
    let mut ids = Vec::new();
    for token in input.split_whitespace() {
        let id: usize = token
            .parse()
            .map_err(|_| anyhow!("无效来源编号：{token}"))?;
        ensure!(
            (1..=max).contains(&id),
            "来源编号超出范围：{id}（可选 1–{max}）"
        );
        ensure!(!ids.contains(&id), "重复来源编号：{id}");
        ids.push(id);
    }
    ids.sort_unstable();
    Ok(ids)
}

fn parse_history_ids(input: &str, max: usize) -> Result<Vec<usize>> {
    let mut ids = Vec::new();
    for token in input.split_whitespace() {
        let raw = token
            .strip_prefix('H')
            .or_else(|| token.strip_prefix('h'))
            .unwrap_or(token);
        let id: usize = raw.parse().map_err(|_| anyhow!("无效历史编号：{token}"))?;
        ensure!(
            (1..=max).contains(&id),
            "历史编号超出范围：{token}（可选 H1–H{max}）"
        );
        ensure!(!ids.contains(&id), "重复历史编号：{token}");
        ids.push(id);
    }
    ids.sort_unstable();
    Ok(ids)
}

fn root_text(preview: &Preview) -> Result<String> {
    preview
        .root()
        .to_str()
        .map(str::to_owned)
        .context("项目路径不是有效 UTF-8")
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

fn print_sources(preview: &Preview) {
    for (index, source) in preview.sources().iter().enumerate() {
        println!(
            "{} {:?}  {} 字节  {} 行",
            index + 1,
            source.path,
            source.bytes,
            source.lines
        );
    }
}

fn print_history(preview: &Preview) {
    for (index, item) in preview.history().iter().enumerate() {
        let short: String = item.commit.chars().take(10).collect();
        println!("H{} {short} {}", index + 1, item.subject);
    }
}

fn file_claims(preview: &Preview, ids: &[usize]) -> Result<Vec<Value>> {
    let mut claims = Vec::with_capacity(ids.len());
    for &id in ids {
        let index = id.checked_sub(1).context("来源编号无效")?;
        let source = preview.sources().get(index).context("来源编号无效")?;
        claims.push(json!({
            "index": id,
            "path": source.path,
            "digest": source.digest(),
        }));
    }
    Ok(claims)
}

fn history_claims(preview: &Preview, ids: &[usize]) -> Result<Vec<Value>> {
    let mut claims = Vec::with_capacity(ids.len());
    for &id in ids {
        let index = id.checked_sub(1).context("历史编号无效")?;
        let item = preview.history().get(index).context("历史编号无效")?;
        claims.push(json!({
            "index": id,
            "commit": item.commit,
            "subject": item.subject,
        }));
    }
    Ok(claims)
}
