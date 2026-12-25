//! orchestrator 测试：DAG 依赖门控与失败传播（台账 D4）。

use super::{setup, FakeWorker};
use crate::orchestrator::Orchestrator;
use crate::state::{ScopeInput, TaskInput};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

/// 建链式 DAG scope（custom 模式显式给边），返回 (scope_id, 任务 id 列表)。
fn chain_scope(store: &crate::state::Store, concurrency: i64) -> (String, Vec<String>) {
    let sid = store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "链式编排",
            mode: "custom",
            join_semantics: "all",
            max_tasks: 5,
            concurrency,
            budget: &json!({ "leaseMs": 60_000, "budgetMs": 60_000 }),
            source: "manual",
            notify_session: None,
        })
        .unwrap()
        .id;
    let ids: Vec<String> = ["第一步", "第二步", "第三步"]
        .iter()
        .map(|t| {
            store
                .create_task(TaskInput {
                    scope_id: &sid,
                    title: t,
                    description: None,
                    model: None,
                    role: None,
                    parent_session_id: None,
                    kind: "llm",
                    command: None,
                })
                .unwrap()
                .id
        })
        .collect();
    store.add_task_deps(&sid, &ids, &[(0, 1), (1, 2)]).unwrap();
    (sid, ids)
}

fn status_of(store: &crate::state::Store, id: &str) -> String {
    store.get_task(id).unwrap().unwrap().status
}

/// 门控：只有无未 verified 上游的 pending 任务能进 ready 被启动。
#[tokio::test]
async fn gating_starts_only_root_and_serializes_chain() {
    let (store, _dir) = setup();
    let engine = Orchestrator::with_backend(store.clone(), Arc::new(FakeWorker));
    let (_sid, ids) = chain_scope(&store, 3);

    engine.tick().unwrap();
    assert_eq!(status_of(&store, &ids[0]), "running", "根任务应被启动");
    assert_eq!(
        status_of(&store, &ids[1]),
        "pending",
        "上游未 verified 不得启动"
    );
    assert_eq!(status_of(&store, &ids[2]), "pending");

    // 第一步经 LLM 核对通过 → 第二步才可启动（链上严格推进）。
    store
        .submit_claim(&ids[0], &json!({"text":"完成"}), &json!([{"kind":"file"}]))
        .unwrap();
    for _ in 0..100 {
        engine.tick().unwrap();
        if status_of(&store, &ids[0]) == "verified" && status_of(&store, &ids[1]) == "running" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(
        status_of(&store, &ids[0]),
        "verified",
        "LLM 核对通过后上游应 verified"
    );
    assert_eq!(
        status_of(&store, &ids[1]),
        "running",
        "上游 verified 后第二步可启动"
    );
    assert_eq!(
        status_of(&store, &ids[2]),
        "pending",
        "第二步未通过前第三步仍 pending"
    );
}

/// ADR 0041 D2：无核对模型时上游停在 verifying 并发出 verify_waiting，下游 DAG 不得提前放行。
#[test]
fn gating_holds_downstream_while_llm_awaits_verifier() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let (_sid, ids) = chain_scope(&store, 3);

    engine.tick().unwrap();
    store
        .submit_claim(&ids[0], &json!({"text":"完成"}), &json!([{"kind":"file"}]))
        .unwrap();
    for _ in 0..3 {
        engine.tick().unwrap();
    }
    assert_eq!(
        status_of(&store, &ids[0]),
        "verifying",
        "无核对模型时根任务挂起等待"
    );
    assert_eq!(
        status_of(&store, &ids[1]),
        "pending",
        "未 verified 不得放行下游"
    );
    assert_eq!(status_of(&store, &ids[2]), "pending");
    let events = store.list_task_events("default", 100).unwrap();
    assert!(
        events.iter().any(|e| e.kind == "task.verify_waiting"),
        "应记录核对等待事件供观测"
    );
}

/// D4 验收主案：链式 0→1→2，1 失败 → 2 变 skipped、scope 收敛 failed、
/// 每个 skipped 任务有 terminal 事件。
#[test]
fn failed_upstream_skips_transitive_downstream_and_scope_fails() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let (sid, ids) = chain_scope(&store, 3);

    // 根任务失败（harness 路径之外的收口同样走 finish_task，如看门狗取消、RPC 判否）。
    engine.tick().unwrap();
    store
        .finish_task(&ids[0], "failed", Some("failed"))
        .unwrap();

    // 传播挂在下一个 tick 的候选挑选前：2 应被置 skipped，scope 收敛 failed。
    engine.tick().unwrap();
    assert_eq!(status_of(&store, &ids[1]), "skipped");
    assert_eq!(status_of(&store, &ids[2]), "skipped");
    engine.tick().unwrap();
    assert_eq!(
        store.get_scope(&sid).unwrap().unwrap().status,
        "failed",
        "全终态且验证不足应收敛 failed"
    );

    let events = store.list_task_events("default", 100).unwrap();
    let skip_events: Vec<_> = events
        .iter()
        .filter(|e| e.kind == "task.skipped" && e.category == "terminal")
        .collect();
    assert_eq!(
        skip_events.len(),
        2,
        "每个 skipped 任务应落一条 terminal 事件"
    );
    for id in &ids[1..] {
        assert!(
            skip_events
                .iter()
                .any(|e| e.task_id.as_deref() == Some(id.as_str())),
            "缺 task.skipped 事件：{id}"
        );
    }
}

/// D4 验收：cancelled 上游同样传播（取消与失败一样让下游永远跑不成）。
#[test]
fn cancelled_upstream_also_propagates_skipped() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let (_sid, ids) = chain_scope(&store, 3);

    engine.tick().unwrap();
    assert_eq!(status_of(&store, &ids[0]), "running");
    // 用户取消根任务（工具面 / RPC 面同走 finish_task）。
    store.finish_task(&ids[0], "cancelled", None).unwrap();

    engine.tick().unwrap();
    assert_eq!(status_of(&store, &ids[1]), "skipped");
    assert_eq!(status_of(&store, &ids[2]), "skipped");
}

/// D4 验收：并发 1 时链上严格串行——同一时刻至多链头在 running。
#[tokio::test]
async fn concurrency_one_serializes_chain_with_worker() {
    let (store, _dir) = setup();
    let engine = Orchestrator::with_backend(store.clone(), Arc::new(FakeWorker));
    let (_sid, ids) = chain_scope(&store, 1);

    for _ in 0..200 {
        engine.tick().unwrap();
        let running: Vec<&String> = ids
            .iter()
            .filter(|id| status_of(&store, id) == "running")
            .collect();
        assert!(
            running.len() <= 1,
            "并发 1 时链上不得同时 running 两个任务：{running:?}"
        );
        if ids.iter().all(|id| {
            matches!(
                status_of(&store, id).as_str(),
                "verified" | "failed" | "skipped" | "cancelled"
            )
        }) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    for id in &ids {
        assert_eq!(status_of(&store, id), "verified", "链应全部通过：{id}");
    }
}

/// notify 摘要（D4 并入 C6 后续）：收敛后含「跳过」计数。
#[test]
fn notify_summary_includes_skipped_count() {
    let (store, _dir) = setup();
    let session = store
        .create_session("通知测试", None, None, None, Some("default"), "main")
        .unwrap();
    let sid = store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "链式通知",
            mode: "custom",
            join_semantics: "all",
            max_tasks: 5,
            concurrency: 3,
            budget: &json!({}),
            source: "session",
            notify_session: None,
        })
        .unwrap()
        .id;
    let ids: Vec<String> = ["头", "尾"]
        .iter()
        .map(|t| {
            store
                .create_task(TaskInput {
                    scope_id: &sid,
                    title: t,
                    description: None,
                    model: None,
                    role: None,
                    parent_session_id: Some(&session.id),
                    kind: "llm",
                    command: None,
                })
                .unwrap()
                .id
        })
        .collect();
    store.add_task_deps(&sid, &ids, &[(0, 1)]).unwrap();

    let engine = Orchestrator::new(store.clone());
    engine.tick().unwrap(); // 建通知基线 + 启动头任务
    store
        .finish_task(&ids[0], "failed", Some("failed"))
        .unwrap();
    engine.tick().unwrap(); // 传播：尾 → skipped（terminal 事件触发通知）
    engine.tick().unwrap(); // drain 通知 + scope 收敛

    let msgs = store.list_messages(&session.id, None).unwrap();
    let notify = msgs
        .iter()
        .find(|m| m.kind == "system" && m.content.contains("编排进度"));
    assert!(notify.is_some(), "父会话应收到进度通知");
    let content = &notify.unwrap().content;
    assert!(
        content.contains("跳过") && content.contains("失败"),
        "摘要应含 ready/skipped 口径计数，实际：{content}"
    );
}
