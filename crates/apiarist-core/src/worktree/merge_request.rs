//! worktree：合并申请（人工批准）与批准后的执行（ADR 0019 D6、spec §6）。
//!
//! 分两段，与既有审批流同构：
//!
//! - [`request_merge`]：**只登记**收件箱风险条目，不动仓库（对齐
//!   `approval::requests::request_project_archive`）；
//! - [`execute_merge`]：**只由** `approval::apply` 在人工批准后调用。
//!
//! `execute_merge` 是 async，因为合并走 [`super::primitives::merge_worktree`]，它与
//! 其余原语共用 `tokio::process` + 超时；审批执行链 `apply` / `decide` 因此改为
//! async。唯一调用方是 RPC 分派，**RPC 方法名与 JSON 字段不变**。

use std::path::Path;

use anyhow::{Context, Result};
use serde_json::{json, Value};

use super::types::MergeReport;
use super::{naming, primitives, probe};
use crate::approval::find_pending;
use crate::audit::{self, AuditEvent};
use crate::state::{InboxItemInput, InboxItemRow, Store};
use crate::tools::canonical;

/// 合并申请的动作名（`payload.action` 与 `source` 共用）。
pub const ACTION: &str = "worktree.merge";

/// 登记一条「合并 worktree」申请；同一 worktree 已有待决申请时复用。
///
/// **不执行合并**：只把「要合并哪个分支、是多少号工作区」写进收件箱，等人工批准。
pub async fn request_merge(
    store: &Store,
    project_id: &str,
    worktree_path: &str,
) -> Result<InboxItemRow> {
    store
        .get_project(project_id)?
        .with_context(|| format!("项目不存在: {project_id}"))?;
    let path = canonical(Path::new(worktree_path));
    let worktree_path = path.to_string_lossy().to_string();
    anyhow::ensure!(
        naming::is_kernel_worktree(project_id, &path),
        "只能合并内核创建的 worktree"
    );
    if let Some(item) = find_pending(store, project_id, ACTION, &worktree_path)? {
        return Ok(item);
    }
    // 分支名从受管列表里取，而不是从目录名反推：列表是 git 的真相读数。
    let entry = primitives::list_worktrees(store, project_id)
        .await?
        .into_iter()
        .find(|e| canonical(Path::new(&e.path)) == path)
        .ok_or_else(|| anyhow::anyhow!("worktree 不在受管列表中：{worktree_path}"))?;

    // 主线脏不阻止申请，但必须让批准人看见：合并可能被 git 拒绝。
    let warnings = match probe::probe_uncached(store, project_id).await {
        Ok(p) if p.dirty_count > 0 => vec![format!(
            "主线有 {} 处未提交改动，合并可能被 git 拒绝",
            p.dirty_count
        )],
        _ => Vec::new(),
    };
    let reason = if warnings.is_empty() {
        "合并会把该工作区分支并入主线；批准前不执行".to_string()
    } else {
        format!(
            "合并会把该工作区分支并入主线；批准前不执行。{}",
            warnings.join("；")
        )
    };
    let item = store.create_inbox_item(InboxItemInput {
        project_id,
        session_id: None,
        kind: "risk",
        title: &format!("申请合并 worktree：{}", entry.branch),
        reason: Some(&reason),
        risk: "high",
        payload: Some(&json!({
            "action": ACTION,
            "projectId": project_id,
            "worktreePath": worktree_path,
            "branch": entry.branch,
            "warnings": warnings,
        })),
        source: Some(ACTION),
    })?;
    let mut ev = AuditEvent::new(None, "worktree.merge.request");
    ev.detail = Some(json!({
        "projectId": project_id,
        "worktreePath": worktree_path,
        "branch": entry.branch,
        "inboxItemId": item.id,
    }));
    audit::record(store, ev);
    Ok(item)
}

/// 执行人工已批准的合并；冲突按审批执行层口径回 `ok = false`，不抛错。
pub async fn execute_merge(
    store: &Store,
    project_id: &str,
    worktree_path: &str,
    author: &str,
) -> Result<MergeReport> {
    primitives::merge_worktree(store, project_id, worktree_path, author).await
}

/// 收件箱把合并申请裁定为拒时补一条审计；非 worktree.merge 条目直接忽略。
pub fn record_denied_if_merge(store: &Store, item: &InboxItemRow) {
    if item.payload.get("action").and_then(Value::as_str) != Some(ACTION) {
        return;
    }
    let mut ev = AuditEvent::new(None, "worktree.merge.denied");
    ev.detail = Some(json!({
        "projectId": item.project_id,
        "worktreePath": item.payload.get("worktreePath"),
        "branch": item.payload.get("branch"),
        "inboxItemId": item.id,
        "author": item.decided_by,
    }));
    audit::record(store, ev);
}
