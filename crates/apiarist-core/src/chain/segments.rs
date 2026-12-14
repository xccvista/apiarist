//! 交付链：分段计算与解析。

use crate::state::{RequirementLinkRow, SpecRequirementRow, Store};

use super::*;

pub(crate) fn build_item(
    req: &SpecRequirementRow,
    link: &RequirementLinkRow,
    label: String,
    status: String,
) -> ChainItem {
    ChainItem {
        requirement_id: req.id.clone(),
        requirement_key: req.key.clone(),
        kind: link.kind.clone(),
        ref_id: link.ref_id.clone(),
        label,
        status,
    }
}

pub(crate) fn segment_key(segment: &str) -> &str {
    SEGMENTS
        .iter()
        .find(|(id, _)| *id == segment)
        .map(|(id, _)| *id)
        .unwrap_or("trace")
}

/// 段状态判定集中在这里（FR-IND-34：不预置占位）。
pub(crate) fn segment_state(id: &str, items: &[ChainItem]) -> (&'static str, String) {
    if items.is_empty() {
        let name = SEGMENTS
            .iter()
            .find(|(s, _)| *s == id)
            .map(|(_, n)| *n)
            .unwrap_or(id);
        return ("empty", format!("本需求尚无「{name}」记录"));
    }
    match id {
        "intent" => ("done", format!("{} 条需求定义", items.len())),
        "plan" => {
            if items.iter().any(|i| is_open_task(&i.status)) {
                ("warn", format!("{} 个关联任务尚未终态", items.len()))
            } else {
                ("done", format!("{} 个关联任务已终态", items.len()))
            }
        }
        "execute" => {
            if items
                .iter()
                .any(|i| i.status == "missing" || is_open_task(&i.status))
            {
                (
                    "warn",
                    format!("{} 条执行记录，存在未完成或已失效引用", items.len()),
                )
            } else {
                ("done", format!("{} 条执行记录", items.len()))
            }
        }
        "evidence" => {
            if items.iter().any(|i| i.status == "missing") {
                ("warn", "存在已失效的证据引用".to_string())
            } else {
                ("done", format!("{} 条客观证据", items.len()))
            }
        }
        "govern" => {
            let pending = items
                .iter()
                .filter(|i| matches!(i.status.as_str(), "pending" | "deferred"))
                .count();
            if pending > 0 {
                ("warn", format!("{pending} 条待裁定"))
            } else {
                ("done", format!("{} 条裁定记录", items.len()))
            }
        }
        "change" => {
            if items.iter().any(|i| i.status == "missing") {
                ("warn", "存在已失效的改动引用".to_string())
            } else {
                ("done", format!("{} 条改动引用", items.len()))
            }
        }
        "asset" => {
            let produced = items.iter().any(|i| {
                matches!(
                    i.status.as_str(),
                    "artifact" | "archived" | "deleted" | "tombstone" | "linked"
                )
            });
            if produced {
                ("done", format!("{} 项关联资产", items.len()))
            } else {
                ("warn", "关联资产仍为 scratch".to_string())
            }
        }
        _ => ("done", format!("{} 条追溯记录", items.len())),
    }
}

pub(crate) fn is_open_task(status: &str) -> bool {
    matches!(
        status,
        "pending" | "running" | "awaiting" | "verifying" | "paused"
    )
}

/// 解析引用对象：返回 (可读标签, 权威状态)；对象已不存在时显式标记 `missing`。
pub(crate) fn resolve(store: &Store, kind: &str, ref_id: &str) -> (String, String) {
    match kind {
        "session" => match store.get_session(ref_id) {
            Ok(Some(s)) => (s.name, s.status),
            _ => (format!("会话 {ref_id}（已清除或不存在）"), "missing".into()),
        },
        "task" => match store.get_task(ref_id) {
            Ok(Some(t)) => (t.title, t.status),
            _ => (format!("任务 {ref_id}（已清除或不存在）"), "missing".into()),
        },
        "asset" => match store.get_asset(ref_id) {
            Ok(Some(a)) => (a.name, a.state),
            _ => (format!("资产 {ref_id}（已清除或不存在）"), "missing".into()),
        },
        "inbox" => match store.get_inbox_item(ref_id) {
            Ok(Some(i)) => (i.title, i.state),
            _ => (
                format!("收件箱项 {ref_id}（已清除或不存在）"),
                "missing".into(),
            ),
        },
        // 消息 / 审计 / 检查器没有单独的按 id 读取接口；
        // 引用本身仍可跳转，状态不臆造。
        _ => (format!("{kind} {ref_id}"), "linked".into()),
    }
}
