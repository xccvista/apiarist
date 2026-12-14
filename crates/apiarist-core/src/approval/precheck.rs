//! 审批：批准前置校验。

use crate::state::{InboxItemRow, Store};

use anyhow::{anyhow, bail, Context, Result};

use serde_json::Value;

use super::*;

// ---------- 批准阶段（先校验，再执行） ----------

/// 批准前只读校验；不产生副作用。失败时条目应继续保持 `pending`。
pub fn precheck(store: &Store, item: &InboxItemRow) -> Result<()> {
    let (action, target) = require_target(item)?;
    match action {
        "asset.delete" => {
            let asset = store
                .get_asset(target)?
                .with_context(|| format!("资产不存在: {target}"))?;
            anyhow::ensure!(
                asset.project_id == item.project_id,
                "跨项目目标被拒绝：资产属于项目 {}，条目属于 {}",
                asset.project_id,
                item.project_id
            );
            anyhow::ensure!(
                matches!(asset.state.as_str(), "scratch" | "artifact" | "archived"),
                "资产当前状态不可删除：{}",
                asset.state
            );
        }
        "project.archive" => {
            anyhow::ensure!(
                target == item.project_id,
                "跨项目目标被拒绝：条目属于 {}，目标项目为 {target}",
                item.project_id
            );
            store.check_project_archivable(target)?;
        }
        "schedule.delete" | "schedule.disable" => {
            let row = store
                .get_schedule(target)?
                .with_context(|| format!("定时不存在: {target}"))?;
            anyhow::ensure!(
                row.project_id == item.project_id,
                "跨项目目标被拒绝：定时属于项目 {}，条目属于 {}",
                row.project_id,
                item.project_id
            );
        }
        "industry.checker.approve" => {
            let pack_id = item
                .payload
                .get("packId")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("检查工具批准缺少 packId"))?;
            let tool_id = item
                .payload
                .get("toolId")
                .and_then(Value::as_str)
                .ok_or_else(|| anyhow!("检查工具批准缺少 toolId"))?;
            let pack = store
                .get_industry_pack(pack_id)?
                .with_context(|| format!("行业包不存在: {pack_id}"))?;
            anyhow::ensure!(!pack.deleted, "行业包已删除: {pack_id}");
            let detail = crate::industry::detail(store, pack_id)?;
            let data = detail
                .get("draft")
                .and_then(|d| d.get("data"))
                .or_else(|| detail.get("revision").and_then(|d| d.get("data")))
                .cloned()
                .unwrap_or(Value::Null);
            let tools = crate::industry::toolgen_tools(&data);
            anyhow::ensure!(
                tools
                    .iter()
                    .any(|t| t.get("id").and_then(Value::as_str) == Some(tool_id)),
                "检查工具不存在: {tool_id}"
            );
        }
        "worktree.merge" => {
            // worktreePath 是外部入参，越权判定落在 naming::is_kernel_worktree：
            // 必须在该项目的内核 worktree 根下，且末段是 `wt-<数字>`。
            anyhow::ensure!(
                crate::worktree::naming::is_kernel_worktree(
                    &item.project_id,
                    std::path::Path::new(target)
                ),
                "跨项目目标被拒绝：worktree 不属于项目 {}",
                item.project_id
            );
        }
        _ => bail!("不支持的收件箱动作：{action}"),
    }
    Ok(())
}
