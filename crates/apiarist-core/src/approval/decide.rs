//! 审批：逐条与批量裁定。

use crate::state::Store;

use anyhow::{Context, Result};

use serde_json::Value;

use super::*;

/// 单条裁定：非待决条目不重复执行；批准前先做只读校验。
///
/// 前置校验失败返回 `Err`，调用方应保留条目为 `pending` 并以错误帧回显。
pub async fn decide(
    store: &Store,
    item_id: &str,
    state: &str,
    by: &str,
) -> Result<DecisionOutcome> {
    ensure_decidable(state)?;
    let item = store
        .get_inbox_item(item_id)?
        .with_context(|| format!("收件箱条目不存在: {item_id}"))?;
    if item.state != "pending" {
        return Ok(DecisionOutcome {
            item_id: item_id.to_string(),
            ok: false,
            state: item.state.clone(),
            effect: Value::Null,
            error: Some("条目非待决，未重复执行".into()),
        });
    }
    if state == "approved" {
        // 校验发生在状态迁移之前：失败时条目仍是 pending。
        precheck(store, &item)?;
    }
    let previous_state = item.state.clone();
    let changed = store.decide_inbox_item(item_id, state, by)?;
    if changed && state == "rejected" {
        // 拒绝对 worktree 合并要留痕；其它动作无需额外审计（apply 只在批准时执行）。
        if let Ok(Some(decided)) = store.get_inbox_item(item_id) {
            crate::worktree::merge_request::record_denied_if_merge(store, &decided);
        }
    }
    let mut effect = Value::Null;
    let mut error = None;
    if changed && state == "approved" {
        let decided = store.get_inbox_item(item_id)?.unwrap_or(item);
        match apply(store, &decided).await {
            Ok(v) => effect = v,
            Err(e) => error = Some(e.to_string()),
        }
    }
    Ok(DecisionOutcome {
        item_id: item_id.to_string(),
        ok: changed,
        state: if changed {
            state.to_string()
        } else {
            previous_state
        },
        effect,
        error,
    })
}

/// 批量裁定：逐项独立处理，单项失败不影响其余条目。
pub async fn decide_batch(
    store: &Store,
    ids: &[String],
    state: &str,
    by: &str,
) -> Result<Vec<DecisionOutcome>> {
    ensure_decidable(state)?;
    let mut outcomes = Vec::with_capacity(ids.len());
    for id in ids {
        match decide(store, id, state, by).await {
            Ok(outcome) => outcomes.push(outcome),
            Err(e) => {
                let current = store
                    .get_inbox_item(id)
                    .ok()
                    .flatten()
                    .map(|i| i.state)
                    .unwrap_or_else(|| "missing".into());
                outcomes.push(DecisionOutcome {
                    item_id: id.clone(),
                    ok: false,
                    state: current,
                    effect: Value::Null,
                    error: Some(e.to_string()),
                });
            }
        }
    }
    Ok(outcomes)
}
