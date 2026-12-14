//! human 决策节点派生侧验收（台账 D7）：超 max_tasks 回滚、投毒检环回滚、多选派生。

use super::super::{ask_json, setup};
use super::{human_scope, status_of};
use crate::state::TaskInput;
use rusqlite::params;
use serde_json::json;

/// B7：派生节点计入 scope.max_tasks，超限整事务回滚（决策节点保持等待、零新任务）。
#[test]
fn answer_exceeding_max_tasks_rolls_back() {
    let (store, _dir) = setup();
    let sid = human_scope(&store, 2);
    let mut ask = ask_json();
    ask["branches"] = json!({
        "A": [{ "title": "任务一" }, { "title": "任务二" }],
        "B": [{ "title": "任务 B" }]
    });
    let decision = store.create_human_task(&sid, "决策", None, &ask).unwrap();
    store.set_task_awaiting_input(&decision.id).unwrap();

    // 现有 1 + 派生 2 > 上限 2 → 拒。
    let err = store
        .answer_human_task(&decision.id, &["A".to_string()], None, "answer")
        .unwrap_err();
    assert!(err.to_string().contains("上限"), "实际: {err}");
    assert_eq!(status_of(&store, &decision.id), "awaiting_input");
    assert_eq!(store.list_tasks("default", Some(&sid)).unwrap().len(), 1);

    // 单选 B（只派生 1 个）→ 1+1 ≤ 2 放行。
    let out = store
        .answer_human_task(&decision.id, &["B".to_string()], None, "answer")
        .unwrap();
    assert_eq!(out.task_ids.len(), 1);
}

/// D7 操作 5：派生后检环。append-only 派生本身构不成环（新节点只有入边），
/// 这里手工投毒既有图（A→B→C→A）模拟库内损坏 / 外部写入，验证兜底：
/// 检环拒绝、事务回滚、原图与决策节点状态原样保留。
#[test]
fn derivation_rolls_back_on_poisoned_cycle() {
    let (store, _dir) = setup();
    let sid = human_scope(&store, 5);
    let a = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "A",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    let b = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "B",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    let c = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "C",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    {
        let conn = rusqlite::Connection::open(super::super::store_path(&store)).unwrap();
        for (down, up) in [(&b.id, &a.id), (&c.id, &b.id), (&a.id, &c.id)] {
            conn.execute(
                "INSERT INTO task_deps(scope_id, task_id, depends_on) VALUES (?1, ?2, ?3)",
                params![sid, down, up],
            )
            .unwrap();
        }
    }
    let decision = store
        .create_human_task(&sid, "决策", None, &ask_json())
        .unwrap();
    store.set_task_awaiting_input(&decision.id).unwrap();

    let err = store
        .answer_human_task(&decision.id, &["A".to_string()], None, "answer")
        .unwrap_err();
    assert!(err.to_string().contains("循环依赖"), "实际: {err}");
    assert_eq!(status_of(&store, &decision.id), "awaiting_input");
    assert_eq!(
        store.list_tasks("default", Some(&sid)).unwrap().len(),
        4,
        "派生任务不得留库"
    );
}

/// 多选：一次选 A+B → 两个分支都物化，claim 记录全部选项。
#[test]
fn multi_choice_materializes_both_branches() {
    let (store, _dir) = setup();
    let sid = human_scope(&store, 5);
    let mut ask = ask_json();
    ask["multi"] = json!(true);
    let decision = store.create_human_task(&sid, "决策", None, &ask).unwrap();
    store.set_task_awaiting_input(&decision.id).unwrap();

    let out = store
        .answer_human_task(
            &decision.id,
            &["A".to_string(), "B".to_string()],
            None,
            "answer",
        )
        .unwrap();
    assert_eq!(out.task_ids.len(), 2);
    assert_eq!(out.choice, vec!["A".to_string(), "B".to_string()]);
    let tasks = store.list_tasks("default", Some(&sid)).unwrap();
    assert!(tasks.iter().any(|t| t.title == "实现策略 A"));
    assert!(tasks.iter().any(|t| t.title == "实现策略 B"));
    let claim = store
        .get_task(&decision.id)
        .unwrap()
        .unwrap()
        .claim
        .unwrap();
    assert_eq!(claim["choices"], json!(["A", "B"]));
    assert_eq!(claim["reason"], json!("answer"));
}
