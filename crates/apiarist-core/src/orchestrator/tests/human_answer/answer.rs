//! human 决策节点作答侧校验（B5）：状态门槛、类型门槛、选项白名单、
//! 单选恰一、无分支选项的 default 回落与拒绝。

use super::super::{ask_json, setup};
use super::{human_scope, status_of};
use crate::state::TaskInput;
use serde_json::json;

/// B5：pending（未进等待）不可答；空选 / 单选多份 / 选项不在问题里 / 非法 reason 全拒。
#[test]
fn answer_validation_rejects_bad_input() {
    let (store, _dir) = setup();
    let sid = human_scope(&store, 5);
    let decision = store
        .create_human_task(&sid, "退款策略决策", None, &ask_json())
        .unwrap();

    // 还没进 awaiting_input（仍 pending）→ 拒。
    let err = store
        .answer_human_task(&decision.id, &["A".to_string()], None, "answer")
        .unwrap_err();
    assert!(err.to_string().contains("等待用户输入"), "实际: {err}");
    store.set_task_awaiting_input(&decision.id).unwrap();

    // 空选 → 拒。
    assert!(store
        .answer_human_task(&decision.id, &[], None, "answer")
        .is_err());
    // 单选题选两份 → 拒。
    let err = store
        .answer_human_task(
            &decision.id,
            &["A".to_string(), "B".to_string()],
            None,
            "answer",
        )
        .unwrap_err();
    assert!(err.to_string().contains("单选"), "实际: {err}");
    // 选项不在问题里 → 拒并列出。
    let err = store
        .answer_human_task(&decision.id, &["C".to_string()], None, "answer")
        .unwrap_err();
    assert!(err.to_string().contains("不在问题里"), "实际: {err}");
    // 非法派生原因 → 拒。
    assert!(store
        .answer_human_task(&decision.id, &["A".to_string()], None, "bogus")
        .unwrap_err()
        .to_string()
        .contains("非法"));
    // 不存在的任务 → 拒。
    assert!(store
        .answer_human_task("no-such-id", &["A".to_string()], None, "answer")
        .is_err());
    // 被拒的作答不改变状态（仍可正常作答）。
    assert_eq!(status_of(&store, &decision.id), "awaiting_input");
}

/// B5：非 human 任务即使被置成 awaiting_input 也不能走作答派生。
#[test]
fn answer_rejects_non_human_task() {
    let (store, _dir) = setup();
    let sid = human_scope(&store, 5);
    let plain = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "普通任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    store.set_task_awaiting_input(&plain.id).unwrap();
    let err = store
        .answer_human_task(&plain.id, &["A".to_string()], None, "answer")
        .unwrap_err();
    assert!(err.to_string().contains("human 决策节点"), "实际: {err}");
}

/// B5：选项无预设分支——无 default_choice 拒（文案指路）；配了 default_choice 按默认分支放行。
#[test]
fn branchless_choice_uses_default_or_rejects() {
    let (store, _dir) = setup();
    let sid = human_scope(&store, 5);
    let mut ask = ask_json();
    ask["options"] = json!(["A", "其他"]);
    ask["branches"] = json!({ "A": [{ "title": "做 A" }] });

    let d1 = store.create_human_task(&sid, "决策一", None, &ask).unwrap();
    store.set_task_awaiting_input(&d1.id).unwrap();
    let err = store
        .answer_human_task(&d1.id, &["其他".to_string()], None, "answer")
        .unwrap_err();
    assert!(err.to_string().contains("没有预设后续任务"), "实际: {err}");
    assert_eq!(status_of(&store, &d1.id), "awaiting_input");

    // 同 scope 第二个决策节点配 default_choice=A → 选「其他」按默认分支放行。
    let mut ask2 = ask;
    ask2["default_choice"] = json!("A");
    let d2 = store
        .create_human_task(&sid, "决策二", None, &ask2)
        .unwrap();
    store.set_task_awaiting_input(&d2.id).unwrap();
    let out = store
        .answer_human_task(&d2.id, &["其他".to_string()], None, "answer")
        .unwrap();
    assert_eq!(out.task_ids.len(), 1);
    let tasks = store.list_tasks("default", Some(&sid)).unwrap();
    assert!(tasks.iter().any(|t| t.title == "做 A"));
}
