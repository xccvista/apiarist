//! 编排调度策略：全是纯函数，调度器据此决定「是否终态、验证够不够、预算还剩多少」。
//!
//! 单列一文件的理由：这些阈值与判定是**行为契约**（改一个数就改了调度语义），
//! 混在 `helpers` 里既不好找，也不容易看出哪些是策略、哪些是管道胶水。

use crate::state::{ScopeRow, Store};
use anyhow::Result;

use super::consts::{DEFAULT_BUDGET_MS, DEFAULT_LEASE_MS, DEFAULT_WINDOW_MS};

/// 内核终态白名单。`skipped` 是上游失败/跳过时的传递不可达（D4 写入，v24 CHECK 已放行）。
/// `awaiting`（等授权）与 `awaiting_input`（D7：human 决策节点等用户作答，跨重启存活）都非终态——等待态不触发收敛。
/// 另一份在 crates/apiarist-view/src/ui/app/orch_labels.rs::task_is_terminal（视图那份多收历史与外部写入口径，故意不等）——改这里必须同步复核那边。
pub(super) fn is_terminal(status: &str) -> bool {
    matches!(status, "verified" | "failed" | "cancelled" | "skipped")
}

pub(super) fn required_verified(scope: &ScopeRow, total: usize) -> usize {
    match scope.join_semantics.as_str() {
        "any" => 1,
        "quorum" => {
            let configured = scope
                .budget
                .get("quorum")
                .and_then(|v| v.as_i64())
                .unwrap_or(0);
            if configured > 0 {
                (configured as usize).min(total.max(1))
            } else {
                (total / 2) + 1
            }
        }
        _ => total,
    }
}

/// 从 `budget_json` 读租约 / 预算 / 合并窗口，按 15 §5 的区间夹紧。
/// RPC 侧（心跳 / 恢复）与调度循环共用同一口径。
pub fn budget_limits(scope: &ScopeRow) -> (i64, i64, i64) {
    let get = |key: &str, default: i64| {
        scope
            .budget
            .get(key)
            .and_then(|v| v.as_i64())
            .unwrap_or(default)
    };
    let lease = get("leaseMs", DEFAULT_LEASE_MS).clamp(5_000, 60_000);
    let budget = get("budgetMs", DEFAULT_BUDGET_MS).clamp(5_000, 60_000);
    let window = get("windowMs", DEFAULT_WINDOW_MS).clamp(0, 3_000);
    (lease, budget, window)
}

/// 统计 `(after, until]` 区间内、非 scheduler 分类的事件数（合并窗口口径）。
pub(super) fn count_external_events(store: &Store, after: i64, until: i64) -> Result<i64> {
    let events = store.task_events_between(after, until)?;
    Ok(events.iter().filter(|e| e.category != "scheduler").count() as i64)
}
