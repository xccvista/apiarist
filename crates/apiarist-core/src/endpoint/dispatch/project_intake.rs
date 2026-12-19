//! dispatch 分支：项目资料接入（保留待复核历史、撤回待复核、确认当前资料并发布、查询待复核）。

use crate::endpoint::{error_frame, resolve_project, result_frame, App};
use crate::project_intake::{
    confirm as confirm_intake, pending_history, retain_history, retract_history, Confirm,
    HistoryEntry,
};
use crate::project_preview::Preview;
use anyhow::{anyhow, ensure, Context, Result};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use super::UNHANDLED;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct FileClaim {
    index: usize,
    path: String,
    digest: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct HistoryClaim {
    index: usize,
    commit: String,
    subject: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RetainRequest {
    project_id: Option<String>,
    root: String,
    selected_history: Vec<HistoryClaim>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ConfirmRequest {
    project_id: Option<String>,
    root: String,
    selected_files: Vec<FileClaim>,
    #[serde(default)]
    selected_history: Vec<HistoryClaim>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct StatusRequest {
    #[serde(default)]
    project_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct RetractRequest {
    #[serde(default)]
    project_id: Option<String>,
    ids: Vec<String>,
}

pub(super) fn dispatch_project_intake(
    app: &Arc<App>,
    method: &str,
    params: &Value,
    id: Value,
) -> String {
    let result = match method {
        "project/intake/retain" => retain(app, params),
        "project/intake/confirm" => confirm(app, params),
        "project/intake/status" => status(app, params),
        "project/intake/retract" => retract(app, params),
        _ => return UNHANDLED.to_string(),
    };
    match result {
        Ok(value) => result_frame(id, value),
        Err(error) => error_frame(id, &error.to_string()),
    }
}

fn retain(app: &Arc<App>, params: &Value) -> Result<Value> {
    let request: RetainRequest =
        serde_json::from_value(params.clone()).context("项目接入请求参数无效")?;
    let project = resolve_project(app, request.project_id.as_deref())?;
    let history = sorted_history(request.selected_history)?;
    ensure!(!history.is_empty(), "请选择要保留的复核历史");
    ensure_project_root(app, &project, &request.root)?;
    let (preview, _, history_ids) = prepare_checked(&request.root, &[], &history)?;
    // 本机所有者已通过显式勾选清单声明本次授权范围；来源/历史内容仍逐一复核。
    let entries = retain_history(&app.store, &project, &preview, &history_ids, |_, _| true)?;
    Ok(json!({
        "projectId": project,
        "entries": entries.iter().map(entry_value).collect::<Vec<_>>(),
    }))
}

fn confirm(app: &Arc<App>, params: &Value) -> Result<Value> {
    let request: ConfirmRequest =
        serde_json::from_value(params.clone()).context("项目接入请求参数无效")?;
    let project = resolve_project(app, request.project_id.as_deref())?;
    let files = sorted_files(request.selected_files)?;
    let history = sorted_history(request.selected_history)?;
    ensure_project_root(app, &project, &request.root)?;
    let (preview, file_ids, history_ids) = prepare_checked(&request.root, &files, &history)?;
    let key = uuid::Uuid::new_v4().to_string();
    let published = confirm_intake(
        &app.store,
        &project,
        &preview,
        Confirm {
            key: &key,
            files: &file_ids,
            history: &history_ids,
        },
        |_, _| true,
    )?;
    Ok(json!({
        "projectId": project,
        "published": {
            "release": published.release,
            "spec": published.spec,
            "changed": published.changed,
            "previous": published.previous,
        },
    }))
}

fn status(app: &Arc<App>, params: &Value) -> Result<Value> {
    let request: StatusRequest =
        serde_json::from_value(params.clone()).context("项目接入请求参数无效")?;
    let project = resolve_project(app, request.project_id.as_deref())?;
    let pending = pending_history(&app.store, &project)?;
    Ok(json!({
        "projectId": project,
        "pendingHistory": pending.iter().map(entry_value).collect::<Vec<_>>(),
    }))
}

/// 撤回待复核历史：记录保留作审计，只从待复核列表移除；重复撤回幂等。
fn retract(app: &Arc<App>, params: &Value) -> Result<Value> {
    let request: RetractRequest =
        serde_json::from_value(params.clone()).context("项目接入请求参数无效")?;
    let project = resolve_project(app, request.project_id.as_deref())?;
    ensure!(request.ids.len() <= 32, "一次最多撤回 32 条待复核历史");
    let retracted = retract_history(&app.store, &project, &request.ids)?;
    Ok(json!({
        "projectId": project,
        "retracted": retracted.ids,
        "pendingHistory": retracted.pending.iter().map(entry_value).collect::<Vec<_>>(),
    }))
}

fn entry_value(entry: &HistoryEntry) -> Value {
    json!({
        "id": entry.id,
        "commit": entry.commit,
        "subject": entry.subject,
        "digest": entry.digest,
        "retainedAt": entry.retained_at,
    })
}

/// 接入写入必须落在项目已绑定的工作目录内，避免用任意 root 污染其他项目。
fn ensure_project_root(app: &Arc<App>, project: &str, root: &str) -> Result<()> {
    let row = app.store.get_project(project)?.context("项目不存在")?;
    let stored = row
        .root_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .context("项目尚未绑定工作目录，请先绑定后再接入")?;
    let bound = Path::new(stored)
        .canonicalize()
        .context("项目工作目录无法访问")?;
    let requested = Path::new(root.trim())
        .canonicalize()
        .context("无法定位项目目录")?;
    ensure!(requested == bound, "来源目录与项目工作目录不一致");
    Ok(())
}

fn sorted_files(mut claims: Vec<FileClaim>) -> Result<Vec<FileClaim>> {
    ensure!(!claims.is_empty(), "请选择要保存的当前资料");
    let mut indexes = HashSet::new();
    let mut paths = HashSet::new();
    for claim in &claims {
        ensure!(claim.index > 0, "无效来源编号");
        ensure!(indexes.insert(claim.index), "重复来源编号");
        ensure!(
            !claim.path.trim().is_empty() && !claim.digest.trim().is_empty(),
            "来源信息不完整"
        );
        ensure!(
            paths.insert(claim.path.replace('\\', "/").to_lowercase()),
            "重复来源"
        );
    }
    claims.sort_by_key(|claim| claim.index);
    Ok(claims)
}

fn sorted_history(mut claims: Vec<HistoryClaim>) -> Result<Vec<HistoryClaim>> {
    let mut indexes = HashSet::new();
    let mut commits = HashSet::new();
    for claim in &claims {
        ensure!(claim.index > 0, "无效历史编号");
        ensure!(indexes.insert(claim.index), "重复历史编号");
        ensure!(!claim.commit.trim().is_empty(), "历史信息不完整");
        ensure!(commits.insert(claim.commit.clone()), "重复历史提交");
    }
    claims.sort_by_key(|claim| claim.index);
    Ok(claims)
}

/// 用当前磁盘内容重建只含所选范围的一次性预览，并核对客户端看到的摘要/提交快照。
fn prepare_checked(
    root: &str,
    files: &[FileClaim],
    history: &[HistoryClaim],
) -> Result<(Preview, Vec<usize>, Vec<usize>)> {
    let path = Path::new(root);
    let file_paths: Vec<String> = files.iter().map(|claim| claim.path.clone()).collect();
    if !files.is_empty() {
        let current = Preview::analyze_scope(path, &file_paths, false)
            .map_err(|_| anyhow!("来源已变化，请重新分析"))?;
        verify_files(&current, files)?;
    }
    if !history.is_empty() {
        let current = Preview::analyze_scope(path, &[], true)
            .map_err(|_| anyhow!("历史已变化，请重新分析"))?;
        verify_history(&current, history)?;
    }
    let preview = Preview::analyze_scope(path, &file_paths, !history.is_empty()).map_err(|_| {
        if files.is_empty() {
            anyhow!("历史已变化，请重新分析")
        } else if history.is_empty() {
            anyhow!("来源已变化，请重新分析")
        } else {
            anyhow!("来源或历史已变化，请重新分析")
        }
    })?;
    verify_files(&preview, files)?;
    let history_ids = verify_history(&preview, history)?;
    Ok((preview, (1..=files.len()).collect(), history_ids))
}

fn verify_files(preview: &Preview, files: &[FileClaim]) -> Result<()> {
    ensure!(
        preview.sources().len() == files.len(),
        "来源已变化，请重新分析"
    );
    for (claim, source) in files.iter().zip(preview.sources()) {
        ensure!(
            source.path == claim.path && source.digest() == claim.digest,
            "来源已变化，请重新分析"
        );
    }
    Ok(())
}

fn verify_history(preview: &Preview, history: &[HistoryClaim]) -> Result<Vec<usize>> {
    let mut ids = Vec::with_capacity(history.len());
    for claim in history {
        let position = preview
            .history()
            .iter()
            .position(|item| item.commit == claim.commit && item.subject == claim.subject)
            .ok_or_else(|| anyhow!("历史已变化，请重新分析"))?;
        ids.push(position + 1);
    }
    Ok(ids)
}
