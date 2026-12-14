//! 编排页答题面板的纯函数（台账 D8 / B5 / B9）：校验映射、派生溯源、提示文案。
//!
//! 校验规则镜像内核 `Store::answer_human_task`（apiarist-core `orchestration_human_answer.rs`）：
//! 内核是判定方，这里只是**前端预演**——同样的拒绝条件提前亮提示、不发 RPC，
//! 双端各一道（B5「校验在内核，UI 不猜」）。ask 字段的读取容错口径与内核
//! `orchestrator/human_ask.rs` 一致（缺失 / 畸形按默认值，不报错）。

use std::collections::HashMap;

use serde_json::Value;

/// 决策节点的 ask 对象；非 human 任务 / 缺列为 None。
pub(crate) fn ask_of(t: &Value) -> Option<&Value> {
    t.get("ask").filter(|v| !v.is_null())
}

/// 该行是否是「等作答的 human 决策节点」：只有它出问题卡入口（作答钮 + 面板）。
/// cancelled / skipped（A3 退场 / B6 跳过）一律 False——终态行不再可答。
pub(crate) fn is_awaiting_human(t: &Value) -> bool {
    t["kind"].as_str() == Some("human") && t["status"].as_str() == Some("awaiting_input")
}

/// 选项文案列表（照内核 `options_of` 口径：非字符串项跳过）。
pub(crate) fn ask_options(ask: &Value) -> Vec<String> {
    ask.get("options")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|x| x.as_str())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default()
}

/// 某选项是否配了分支模板（`ask.branches[选项]`）。
fn has_branch(ask: &Value, choice: &str) -> bool {
    ask.get("branches").and_then(|b| b.get(choice)).is_some()
}

/// 默认选项（超时放行用，A3）；缺失 / 空白按 None。
fn default_choice(ask: &Value) -> Option<String> {
    ask.get("default_choice")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

/// B5 前端校验：返回 `Some(提示文案)` = 确认应被拦下（不发 RPC），`None` = 可提交。
///
/// 与内核同一条规则的三段：
/// 1. 一个都没选 → 提示先选（单选必填的 UI 形态）；
/// 2. 所选选项全都有分支 → 放行；
/// 3. 有无分支的选项混选 → 拦（内核只在「一个分支都没收到」时才回落 default_choice，
///    混选必拒）；全都没分支时仅当 default_choice 自身配了分支才放行。
pub(crate) fn confirm_gate(ask: &Value, selected: &[String]) -> Option<String> {
    if selected.is_empty() {
        return Some("请先选择一个方案，再确认".to_string());
    }
    let missing: Vec<&str> = selected
        .iter()
        .map(|c| c.as_str())
        .filter(|c| !has_branch(ask, c))
        .collect();
    if missing.is_empty() {
        return None;
    }
    let any_branch = selected.iter().any(|c| has_branch(ask, c));
    if !any_branch {
        if let Some(d) = default_choice(ask) {
            if has_branch(ask, &d) {
                return None;
            }
        }
    }
    Some(format!(
        "选项「{}」没有预设后续任务，请改选，或在路线 (b) 下由模型派生",
        missing.join("、")
    ))
}

/// 超时 / 默认选项提示行；两者都没有时 None（面板不占行）。
pub(crate) fn fmt_default_hint(ask: &Value) -> Option<String> {
    let d = default_choice(ask)?;
    let ms = ask
        .get("human_timeout_ms")
        .and_then(|v| v.as_i64())
        .filter(|m| *m > 0);
    Some(match ms {
        Some(ms) => format!("超时（{ms}ms）将按「{d}」自动放行"),
        None => format!("默认选项：「{d}」（未设超时，不会自动放行）"),
    })
}

/// B9 派生溯源：`dag.derived` 事件 → {派生 task id → 溯源文案}。
///
/// 事件与任务都来自 `orchestration/status` 快照（events 里 `type == "dag.derived"`，
/// payload 契约见内核 `HumanAnswerOutcome::payload`）。决策节点标题从 tasks 反查；
/// 查不到（事件早于任务快照边界）回落显示决策 id——溯源行宁缺信息不缺行。
pub(crate) fn dag_derived_traces(events: &[Value], tasks: &[Value]) -> HashMap<String, String> {
    let mut out: HashMap<String, String> = HashMap::new();
    for e in events {
        if e["type"].as_str() != Some("dag.derived") {
            continue;
        }
        let Some(payload) = e.get("payload") else {
            continue;
        };
        let Some(task_ids) = payload["task_ids"].as_array() else {
            continue;
        };
        let decision = payload["decision_task_id"].as_str().unwrap_or("");
        let title = tasks
            .iter()
            .find(|t| t["id"].as_str() == Some(decision))
            .and_then(|t| t["title"].as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(decision);
        let choice = payload["choice"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str())
                    .collect::<Vec<_>>()
                    .join("、")
            })
            .unwrap_or_default();
        let text = format!("由「{title}」按分支「{choice}」派生");
        for id in task_ids.iter().filter_map(|v| v.as_str()) {
            out.insert(id.to_string(), text.clone());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn ask() -> Value {
        json!({
            "question": "选哪个方案？",
            "options": ["方案A", "方案B", "其他"],
            "multi": false,
            "default_choice": "方案A",
            "human_timeout_ms": 60000,
            "branches": {
                "方案A": [{ "title": "做 A" }],
                "方案B": [{ "title": "跑 B 脚本", "kind": "command", "command": "echo b" }]
            }
        })
    }

    #[test]
    fn gate_blocks_empty_selection() {
        assert_eq!(
            confirm_gate(&ask(), &[]).as_deref(),
            Some("请先选择一个方案，再确认")
        );
    }

    #[test]
    fn gate_passes_branch_backed_choice() {
        assert_eq!(confirm_gate(&ask(), &["方案B".to_string()]), None);
    }

    #[test]
    fn gate_blocks_branchless_choice_without_fallback() {
        // 「其他」没有分支，但 default_choice（方案A）有分支 → 内核会按默认放行。
        assert_eq!(confirm_gate(&ask(), &["其他".to_string()]), None);
        let no_default = ask();
        let mut no_default = no_default;
        no_default.as_object_mut().unwrap().remove("default_choice");
        let hint = confirm_gate(&no_default, &["其他".to_string()]);
        assert!(hint.unwrap().contains("没有预设后续任务"));
    }

    #[test]
    fn gate_blocks_mixed_selection() {
        // 混选（有分支 + 无分支）内核必拒：只在「一个分支都没收到」时才回落默认。
        let hint = confirm_gate(&ask(), &["方案A".to_string(), "其他".to_string()]);
        assert!(hint.unwrap().contains("其他"));
    }

    #[test]
    fn default_hint_covers_timeout_and_plain() {
        assert_eq!(
            fmt_default_hint(&ask()).as_deref(),
            Some("超时（60000ms）将按「方案A」自动放行")
        );
        let plain = json!({ "default_choice": "B" });
        assert!(fmt_default_hint(&plain).unwrap().contains("未设超时"));
        assert_eq!(fmt_default_hint(&json!({})), None);
    }

    #[test]
    fn traces_map_derived_tasks_to_source_line() {
        let events = json!([
            { "type": "dag.derived", "payload": {
                "decision_task_id": "th", "choice": ["方案A"], "note": null,
                "task_ids": ["ta", "tb"], "reason": "answer" } },
            { "type": "task.verified", "payload": null }
        ]);
        let tasks = json!([
            { "id": "th", "title": "方案评审" },
            { "id": "ta", "title": "做 A" }
        ]);
        let m = dag_derived_traces(events.as_array().unwrap(), tasks.as_array().unwrap());
        assert_eq!(
            m.get("ta").map(String::as_str),
            Some("由「方案评审」按分支「方案A」派生")
        );
        assert_eq!(
            m.get("tb").map(String::as_str),
            Some("由「方案评审」按分支「方案A」派生")
        );
        assert_eq!(m.len(), 2);
    }

    #[test]
    fn traces_fall_back_to_decision_id_and_multi_choice() {
        let events = json!([
            { "type": "dag.derived", "payload": {
                "decision_task_id": "gone", "choice": ["A", "B"],
                "task_ids": ["tx"], "reason": "timeout" } }
        ]);
        let m = dag_derived_traces(events.as_array().unwrap(), &[]);
        assert_eq!(
            m.get("tx").map(String::as_str),
            Some("由「gone」按分支「A、B」派生")
        );
        assert!(dag_derived_traces(&[], &[]).is_empty());
    }

    #[test]
    fn awaiting_human_predicate() {
        let waiting = json!({ "kind": "human", "status": "awaiting_input" });
        assert!(is_awaiting_human(&waiting));
        for s in ["cancelled", "skipped", "verified"] {
            assert!(!is_awaiting_human(&json!({ "kind": "human", "status": s })));
        }
        assert!(!is_awaiting_human(
            &json!({ "kind": "llm", "status": "awaiting_input" })
        ));
    }
}
