//! orchestrator 测试：human 决策节点的 tick 驱动端到端（台账 D7 验收）。
//!
//! 覆盖五条验收：ready→awaiting_input→作答物化（未选分支绝不进库、其它行原样、
//! 派生边上游=决策节点）；重启恢复（awaiting_input 存活、awaiting 仍判 failed、
//! 决策节点无 restart-awaiting 事件）；超时放行（配 default_choice 到点派生 +
//! dag.derived 事件带 task_ids；未配则一直等）；human 等待不影响并行分支派发
//! 与最终收敛（并发 1 也不占额度）。

use super::{ask_json, backdate_task, setup, FakeWorker};
use crate::orchestrator::Orchestrator;
use crate::state::{ScopeInput, TaskInput};
use serde_json::json;
use std::sync::Arc;

fn human_scope(store: &Arc<crate::state::Store>, max_tasks: i64, concurrency: i64) -> String {
    store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "测试编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks,
            concurrency,
            budget: &json!({ "leaseMs": 3_600_000, "budgetMs": 18_000_000 }),
            source: "manual",
            notify_session: None,
        })
        .unwrap()
        .id
}

fn status_of(store: &Arc<crate::state::Store>, id: &str) -> String {
    store
        .get_task(id)
        .unwrap()
        .map(|t| t.status)
        .unwrap_or_else(|| "<absent>".into())
}

/// 验收 1：ready → awaiting_input → 作答 A → A 物化 / B 绝不进库 / 其它行原样。
#[test]
fn ready_human_awaits_and_answer_materializes_only_chosen_branch() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = human_scope(&store, 5, 3);
    let decision = store
        .create_human_task(&sid, "退款策略决策", None, &ask_json())
        .unwrap();
    let other = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "并行调研",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();

    engine.tick().unwrap();
    assert_eq!(status_of(&store, &decision.id), "awaiting_input");
    assert_eq!(
        status_of(&store, &other.id),
        "running",
        "human 等待不得影响并行分支派发"
    );
    // 问题卡事件已落（ask 契约随 payload 带出）。
    let events = store.list_task_events("default", 100).unwrap();
    assert!(events.iter().any(|e| {
        e.kind == "task.awaiting_input" && e.task_id.as_deref() == Some(decision.id.as_str())
    }));

    // 作答 A：物化 A 分支，claim 记答案。
    let out = store
        .answer_human_task(&decision.id, &["A".to_string()], Some("按成本定"), "answer")
        .unwrap();
    assert_eq!(out.choice, vec!["A".to_string()]);
    assert_eq!(out.task_ids.len(), 1);
    assert_eq!(status_of(&store, &decision.id), "verified");
    let drow = store.get_task(&decision.id).unwrap().unwrap();
    let claim = drow.claim.unwrap();
    assert_eq!(claim["choices"], json!(["A"]));
    assert_eq!(claim["note"], json!("按成本定"));

    // append-only：未选分支绝不进库；其它行状态原样；派生边上游 = 决策节点。
    let tasks = store.list_tasks("default", Some(&sid)).unwrap();
    assert_eq!(tasks.len(), 3);
    assert!(tasks.iter().any(|t| t.title == "实现策略 A"));
    assert!(!tasks.iter().any(|t| t.title == "实现策略 B"));
    assert_eq!(status_of(&store, &other.id), "running");
    let deps = store.list_task_deps(&sid).unwrap();
    assert!(deps.contains(&(out.task_ids[0].clone(), decision.id.clone())));

    // 答完不能再答（仅 awaiting_input 可答）。
    let err = store
        .answer_human_task(&decision.id, &["B".to_string()], None, "answer")
        .unwrap_err();
    assert!(err.to_string().contains("等待用户输入"), "实际: {err}");
}

/// 验收 2：重启恢复——awaiting_input 原样存活；awaiting 仍转 failed；
/// 决策节点不写 restart-awaiting 失败事件。
#[test]
fn restart_keeps_awaiting_input_and_still_fails_awaiting() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = human_scope(&store, 5, 3);
    let decision = store
        .create_human_task(&sid, "决策", None, &ask_json())
        .unwrap();
    let approver = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "等授权任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    engine.tick().unwrap();
    assert_eq!(status_of(&store, &decision.id), "awaiting_input");
    // 造一个 awaiting（等授权）任务：tick 已置 running → 转 awaiting。
    store.set_task_awaiting(&approver.id).unwrap();

    // 模拟重启：新 Orchestrator 走启动恢复。
    let engine2 = Orchestrator::new(store.clone());
    engine2.recover_on_start();
    assert_eq!(
        status_of(&store, &decision.id),
        "awaiting_input",
        "awaiting_input 必须跨重启存活"
    );
    assert_eq!(
        status_of(&store, &approver.id),
        "failed",
        "awaiting 仍按既有语义转 failed"
    );
    let events = store.list_task_events("default", 200).unwrap();
    assert!(
        !events.iter().any(|e| {
            e.kind == "task.failed" && e.task_id.as_deref() == Some(decision.id.as_str())
        }),
        "决策节点不得落 restart-awaiting 失败事件"
    );
    assert!(events.iter().any(|e| {
        e.kind == "task.failed" && e.task_id.as_deref() == Some(approver.id.as_str())
    }));

    // 重启后继续 tick：等待中的决策节点可正常作答派生（锚点跨重启有效）。
    let out = store
        .answer_human_task(&decision.id, &["B".to_string()], None, "answer")
        .unwrap();
    assert_eq!(out.task_ids.len(), 1);
}

/// 验收 3a：配 default_choice + human_timeout_ms → 到点自动放行派生，
/// dag.derived 事件 payload 带 reason=timeout 与 task_ids（A2 审计契约）。
#[test]
fn timeout_passes_with_default_choice() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = human_scope(&store, 5, 3);
    let mut ask = ask_json();
    ask["default_choice"] = json!("B");
    ask["human_timeout_ms"] = json!(1000);
    let decision = store.create_human_task(&sid, "决策", None, &ask).unwrap();
    engine.tick().unwrap();
    assert_eq!(status_of(&store, &decision.id), "awaiting_input");

    // 模拟到点：把进入时刻（updated_at）拨过超时线。
    backdate_task(&store, &decision.id, 2000);
    engine.tick().unwrap();
    assert_eq!(status_of(&store, &decision.id), "verified");
    let tasks = store.list_tasks("default", Some(&sid)).unwrap();
    assert!(tasks.iter().any(|t| t.title == "实现策略 B"));
    assert!(!tasks.iter().any(|t| t.title == "实现策略 A"));

    let events = store.list_task_events("default", 100).unwrap();
    let derived = events
        .iter()
        .find(|e| e.kind == "dag.derived")
        .expect("应有 dag.derived 事件");
    let payload = derived.payload.as_ref().expect("payload");
    assert_eq!(payload["reason"], json!("timeout"));
    assert_eq!(payload["decision_task_id"], json!(decision.id));
    assert_eq!(payload["task_ids"].as_array().unwrap().len(), 1);
    assert_eq!(payload["choice"], json!(["B"]));
}

/// 验收 3b：未配 default_choice → 到点也继续等（不判 failed、scope 不收敛，有意）。
#[test]
fn timeout_waits_without_default_choice() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = human_scope(&store, 5, 3);
    let mut ask = ask_json();
    ask["human_timeout_ms"] = json!(1000);
    let decision = store.create_human_task(&sid, "决策", None, &ask).unwrap();
    engine.tick().unwrap();
    backdate_task(&store, &decision.id, 60_000);
    engine.tick().unwrap();
    assert_eq!(
        status_of(&store, &decision.id),
        "awaiting_input",
        "未配 default_choice 不得超时放行"
    );
    let events = store.list_task_events("default", 100).unwrap();
    assert!(!events.iter().any(|e| e.kind == "dag.derived"));
    assert_eq!(store.get_scope(&sid).unwrap().unwrap().status, "running");
}

/// 验收 5：并发 1 时 human 不占额度——同 tick 普通任务照常派发；
/// 决策节点未决 → scope 不收敛；作答派生跑完后 → done。
#[tokio::test]
async fn human_wait_does_not_block_parallel_and_convergence() {
    let (store, _dir) = setup();
    let engine = Orchestrator::with_backend(store.clone(), Arc::new(FakeWorker));
    let sid = human_scope(&store, 5, 1);
    let decision = store
        .create_human_task(&sid, "决策", None, &ask_json())
        .unwrap();
    let worker = store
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

    engine.tick().unwrap();
    assert_eq!(
        status_of(&store, &worker.id),
        "running",
        "并发 1 下 human 不得占用额度"
    );
    assert_eq!(status_of(&store, &decision.id), "awaiting_input");

    // 普通任务跑完（FakeWorker：complete → claim → verifying → verified）。
    for _ in 0..200 {
        engine.tick().unwrap();
        if status_of(&store, &worker.id) == "verified" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(status_of(&store, &worker.id), "verified");
    // 决策节点非终态 → scope 不收口。
    assert_eq!(store.get_scope(&sid).unwrap().unwrap().status, "running");

    // 作答 → 派生 → 跑完后 scope 收敛 done。
    store
        .answer_human_task(&decision.id, &["A".to_string()], None, "answer")
        .unwrap();
    for _ in 0..200 {
        engine.tick().unwrap();
        if store.get_scope(&sid).unwrap().unwrap().status == "done" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert_eq!(
        store.get_scope(&sid).unwrap().unwrap().status,
        "done",
        "作答派生的节点跑完后 scope 应收敛"
    );
}
