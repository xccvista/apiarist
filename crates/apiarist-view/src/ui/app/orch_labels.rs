//! 编排页的枚举中文化与状态派生。
//!
//! 取值域一律照内核 schema 的 CHECK 约束（`apiarist-core` v7 迁移里的 scopes / tasks /
//! task_events 三张表）：`scopes.status`、`scopes.source`、`tasks.status`、`tasks.kind`、
//! 事件 `category`。**表外值原样回显**——界面不把未知档位伪装成某个已知档位
//! （与 `constants::auth_mode_hint` 同一纪律）。

use serde_json::Value;

use crate::ui::helpers_parse::{fmt_evidence, safe_text};

/// 编排状态（`scopes.status`）。
pub(crate) fn scope_status_label(status: &str) -> String {
    match status {
        "running" => "运行中".into(),
        "paused" => "已暂停".into(),
        "stopped" => "已停止".into(),
        "done" => "已完成".into(),
        "failed" => "已失败".into(),
        "deleted" => "已删除".into(),
        "" => "未知".into(),
        other => other.to_string(),
    }
}

/// 子任务状态（`tasks.status`）。`queued` / `dispatched` 不是表内取值，
/// 是受理回执口径，保留原有文案以免回执语义丢失。
/// `awaiting_input`（D7）是 human 决策节点等用户作答，非终态；`skipped`（D4/B6）
/// 是上游失败传播的跳过终态。
pub(crate) fn task_status_label(status: &str) -> String {
    match status {
        "pending" => "待执行".into(),
        "running" => "执行中".into(),
        "awaiting" => "等授权".into(),
        "awaiting_input" => "待用户".into(),
        "skipped" => "已跳过".into(),
        "paused" => "已暂停".into(),
        "verifying" => "核对中".into(),
        "verified" => "已验证".into(),
        "failed" => "已失败".into(),
        "cancelled" => "已取消".into(),
        "queued" | "dispatched" => "已受理·非完成".into(),
        "" => "未知".into(),
        other => other.to_string(),
    }
}

/// 编排来源（`scopes.source`）：这个编排是谁开起来的。
pub(crate) fn scope_source_label(source: &str) -> String {
    match source {
        "manual" => "手动".into(),
        "session" => "会话派发".into(),
        "schedule" => "定时".into(),
        "" => "未知".into(),
        other => other.to_string(),
    }
}

/// 子任务执行方式（`tasks.kind`，v23 起有列，v24 扩 `human`）。`model` 是
/// `TaskResult.source` 的口径，与 `llm` 同义；列缺失（v23 之前的库）按模型口径回落。
pub(crate) fn task_kind_label(kind: &str) -> String {
    match kind {
        "llm" | "model" | "" => "模型".into(),
        "command" => "命令".into(),
        "human" => "人工".into(),
        other => other.to_string(),
    }
}

/// 子任务返回状态（`TaskResult.status`：succeeded / failed）。
pub(crate) fn result_status_label(status: &str) -> String {
    match status {
        "succeeded" => "成功".into(),
        "failed" => "失败".into(),
        "" => "未知".into(),
        other => other.to_string(),
    }
}

/// 结果摘要：`TaskResult::claim()` 的落库形态是 `{text, source, status, model}`。
/// 有 `text` 就摆人话（状态 + 执行方式 + 摘要），否则回落原始 JSON——不吞掉老数据。
pub(crate) fn fmt_task_claim(v: Option<&Value>) -> String {
    let Some(claim) = v else {
        return "—".to_string();
    };
    let Some(text) = claim.get("text").and_then(Value::as_str) else {
        return fmt_evidence(claim);
    };
    let status = result_status_label(claim.get("status").and_then(Value::as_str).unwrap_or(""));
    let source = task_kind_label(claim.get("source").and_then(Value::as_str).unwrap_or(""));
    format!("{status}（{source}）· {}", one_line_text(text, 240))
}

/// 任务是否已终态：决定 task 行显示「重试 / 已终态 / 终止」中的哪一个。
/// 内核 `tasks.status` v24 起有 10 个取值，白名单里多出来的几项是历史与外部写入口径的容错。
/// `awaiting_input`（D7：决策节点等用户作答）非终态，见下方测试断言。
/// 另一份在 crates/apiarist-core/src/orchestrator/policy.rs::is_terminal（内核那份收 verified/failed/cancelled/skipped）——改这里必须同步复核那边。
pub(crate) fn task_is_terminal(status: &str) -> bool {
    matches!(
        status,
        "verified"
            | "completed"
            | "failed"
            | "cancelled"
            | "skipped"
            | "canceled"
            | "done"
            | "success"
            | "error"
            | "timeout"
            | "timed_out"
            | "stopped"
            | "aborted"
            | "archived"
    )
}

/// 任务行的状态取值：`status` 缺失时回落 `state`（旧口径），统一小写后比对。
pub(crate) fn task_status_key(t: &Value) -> String {
    t["status"]
        .as_str()
        .or_else(|| t["state"].as_str())
        .unwrap_or("")
        .to_lowercase()
}

/// rail「编排」徽标计数：最近一次编排快照里还没进终态的任务数。
/// 快照只在进入编排页 / 切项目 / 编排页收到事件时刷新，徽标是「已知口径」而非实时值。
pub(crate) fn orch_open_task_count(tasks: &[Value]) -> usize {
    tasks
        .iter()
        .filter(|t| !task_is_terminal(&task_status_key(t)))
        .count()
}

/// 单行截断：命令原文与模型摘要都可能带换行与控制字符，直接塞进行内会撑破布局。
pub(crate) fn one_line_text(s: &str, n: usize) -> String {
    let clean = safe_text(s);
    let mut out = String::new();
    for (i, c) in clean.chars().enumerate() {
        if i >= n {
            out.push('…');
            break;
        }
        out.push(if c == '\n' { ' ' } else { c });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn scope_status_covers_kernel_vocabulary() {
        for (raw, zh) in [
            ("running", "运行中"),
            ("paused", "已暂停"),
            ("stopped", "已停止"),
            ("done", "已完成"),
            ("failed", "已失败"),
            ("deleted", "已删除"),
        ] {
            assert_eq!(scope_status_label(raw), zh);
        }
    }

    #[test]
    fn task_status_covers_kernel_vocabulary() {
        for (raw, zh) in [
            ("pending", "待执行"),
            ("running", "执行中"),
            ("awaiting", "等授权"),
            ("awaiting_input", "待用户"),
            ("skipped", "已跳过"),
            ("paused", "已暂停"),
            ("verifying", "核对中"),
            ("verified", "已验证"),
            ("failed", "已失败"),
            ("cancelled", "已取消"),
            ("queued", "已受理·非完成"),
            ("dispatched", "已受理·非完成"),
        ] {
            assert_eq!(task_status_label(raw), zh);
        }
    }

    #[test]
    fn unknown_values_are_echoed_not_disguised() {
        assert_eq!(scope_status_label("weird"), "weird");
        assert_eq!(task_status_label("weird"), "weird");
        assert_eq!(scope_source_label("weird"), "weird");
        assert_eq!(result_status_label("weird"), "weird");
        assert_eq!(scope_status_label(""), "未知");
        assert_eq!(task_status_label(""), "未知");
    }

    #[test]
    fn source_and_kind_labels() {
        assert_eq!(scope_source_label("manual"), "手动");
        assert_eq!(scope_source_label("session"), "会话派发");
        assert_eq!(scope_source_label("schedule"), "定时");
        assert_eq!(task_kind_label("llm"), "模型");
        assert_eq!(task_kind_label("command"), "命令");
        assert_eq!(task_kind_label("human"), "人工");
        // v23 之前没有 kind 列：按模型口径回落，不显示空白。
        assert_eq!(task_kind_label(""), "模型");
        assert_eq!(task_kind_label("model"), "模型");
    }

    #[test]
    fn terminal_predicate_matches_render_contract() {
        for s in [
            "verified",
            "failed",
            "cancelled",
            "skipped",
            "canceled",
            "done",
            "aborted",
        ] {
            assert!(task_is_terminal(s), "{s} 应为终态");
        }
        for s in [
            "pending",
            "running",
            "awaiting",
            "awaiting_input",
            "paused",
            "verifying",
        ] {
            assert!(!task_is_terminal(s), "{s} 不应为终态");
        }
    }

    #[test]
    fn open_task_count_ignores_terminal_and_reads_state_fallback() {
        let tasks = vec![
            json!({"status": "running"}),
            json!({"status": "verified"}),
            json!({"state": "running"}),
            json!({"status": "failed"}),
            json!({"status": "awaiting"}),
        ];
        assert_eq!(orch_open_task_count(&tasks), 3);
        assert_eq!(orch_open_task_count(&[]), 0);
    }

    #[test]
    fn claim_summary_prefers_human_text() {
        let claim = json!({"text": "已生成报告", "source": "model", "status": "succeeded"});
        assert_eq!(fmt_task_claim(Some(&claim)), "成功（模型）· 已生成报告");
        let failed = json!({"text": "退出码 1", "source": "command", "status": "failed"});
        assert_eq!(fmt_task_claim(Some(&failed)), "失败（命令）· 退出码 1");
    }

    #[test]
    fn claim_summary_falls_back_for_legacy_shapes() {
        assert_eq!(fmt_task_claim(None), "—");
        assert_eq!(fmt_task_claim(Some(&json!("纯文本回执"))), "纯文本回执");
        let legacy = json!({"note": "老数据"});
        assert!(fmt_task_claim(Some(&legacy)).contains("老数据"));
    }

    #[test]
    fn claim_summary_truncates_long_text_to_one_line() {
        let long = "报".repeat(400);
        let claim = json!({"text": long, "source": "model", "status": "succeeded"});
        let out = fmt_task_claim(Some(&claim));
        assert!(out.ends_with('…'), "超长摘要应以省略号收尾：{out}");
        assert!(!out.contains('\n'), "摘要不得带换行：{out}");
    }
}
