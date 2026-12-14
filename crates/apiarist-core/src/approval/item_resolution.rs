//! 审批条目解析：从收件箱条目里取出动作与目标、定位待决记录、判断还可否裁定。

use crate::state::{InboxItemRow, Store};

use anyhow::{anyhow, Result};

use serde_json::Value;

use super::*;

/// 条目 payload 中的动作名。
pub fn action_of(item: &InboxItemRow) -> Option<&str> {
    item.payload
        .get("action")
        .and_then(Value::as_str)
        .filter(|a| SUPPORTED_ACTIONS.contains(a))
}

/// 条目 payload 中的目标 id（按动作取对应字段）。
pub fn target_id_of(item: &InboxItemRow) -> Option<&str> {
    let key = match action_of(item)? {
        "asset.delete" => "assetId",
        "project.archive" => "projectId",
        "schedule.delete" | "schedule.disable" => "scheduleId",
        "industry.checker.approve" => "checkerKey",
        "worktree.merge" => "worktreePath",
        _ => return None,
    };
    item.payload.get(key).and_then(Value::as_str)
}

pub(crate) fn require_target(item: &InboxItemRow) -> Result<(&str, &str)> {
    let action =
        action_of(item).ok_or_else(|| anyhow!("收件箱条目缺少受支持的动作（payload.action）"))?;
    let target = target_id_of(item).ok_or_else(|| anyhow!("收件箱条目缺少目标 id（{action}）"))?;
    Ok((action, target))
}

/// 同一动作 + 同一目标已有待决申请时复用，避免重复登记。
pub(crate) fn find_pending(
    store: &Store,
    project_id: &str,
    action: &str,
    target_id: &str,
) -> Result<Option<InboxItemRow>> {
    let pending = store.list_inbox_items(Some(project_id), Some("pending"), Some("risk"), 500)?;
    Ok(pending
        .into_iter()
        .find(|item| action_of(item) == Some(action) && target_id_of(item) == Some(target_id)))
}

pub(crate) fn ensure_decidable(state: &str) -> Result<()> {
    anyhow::ensure!(
        matches!(state, "approved" | "rejected" | "deferred" | "resolved"),
        "裁定状态必须是 approved / rejected / deferred / resolved"
    );
    Ok(())
}
