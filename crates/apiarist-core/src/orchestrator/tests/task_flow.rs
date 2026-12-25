//! orchestrator 测试：任务生命周期（启动 / 验证 / 预算 / worker 执行）。

use super::{scope, setup, FakeWorker};
use crate::orchestrator::Orchestrator;
use crate::state::{ScopeInput, TaskInput};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

/// ADR 0041 D2：无核对模型时 llm 任务提交合法 claim 后保持 `verifying` 等待核对端点，
/// 不再由确定性摘要检查自动放行（阻断旧 fail-open）。
#[test]
fn engine_without_verifier_keeps_llm_in_verifying_without_auto_pass() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = scope(&store, 60_000, 60_000);
    let task = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "写报告",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();

    engine.tick().unwrap();
    let t = store.get_task(&task.id).unwrap().unwrap();
    assert_eq!(t.status, "running", "并发未超限应被调度启动");

    assert!(
        store
            .submit_claim(&task.id, &json!({"text":"完成"}), &json!([{"kind":"file"}]))
            .unwrap(),
        "running 任务提交声明应成功进入 verifying"
    );
    for _ in 0..3 {
        engine.tick().unwrap();
    }
    assert_eq!(
        store.get_task(&task.id).unwrap().unwrap().status,
        "verifying",
        "无核对模型时 llm 不得自动判 verified"
    );
    assert_eq!(
        store.get_scope(&sid).unwrap().unwrap().status,
        "running",
        "未验证通过的编排不得收敛为 done"
    );
    let events = store.list_task_events("default", 100).unwrap();
    assert_eq!(
        events
            .iter()
            .filter(|e| e.kind == "task.verify_waiting")
            .count(),
        1,
        "同一 epoch 的核对等待事件应幂等去重为 1 条"
    );
    assert!(
        !events.iter().any(|e| e.kind == "task.verified"),
        "不应出现 task.verified 事件"
    );
}

#[test]
fn no_evidence_claim_fails_and_never_verified() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = scope(&store, 60_000, 60_000);
    let task = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "无证据",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    engine.tick().unwrap();
    store
        .submit_claim(&task.id, &json!({"text":"我完成了"}), &json!([]))
        .unwrap();
    engine.tick().unwrap();
    let t = store.get_task(&task.id).unwrap().unwrap();
    assert_eq!(t.status, "failed");
    assert_eq!(t.verdict.as_deref(), Some("failed"));
    engine.tick().unwrap();
    assert_eq!(store.get_scope(&sid).unwrap().unwrap().status, "failed");
}

#[test]
fn budget_exhaustion_cancels_task() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    // 预算下限 5s，但调度 tick 扣 500ms：直接构造只剩 400ms 的任务。
    let sid = scope(&store, 60_000, 5_000);
    let task = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "仓鼠轮",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    let now = chrono::Utc::now().timestamp_millis();
    store.start_task(&task.id, now + 60_000, 400).unwrap();

    engine.tick().unwrap();
    let t = store.get_task(&task.id).unwrap().unwrap();
    assert_eq!(t.status, "cancelled", "进度预算耗尽应终止任务");
    let events = store.list_task_events("default", 100).unwrap();
    assert!(events.iter().any(|e| e.kind == "task.probe"));
    assert!(events.iter().any(|e| e.kind == "task.cancelled"));
}

#[tokio::test]
async fn worker_executes_and_llm_verifies_to_verified() {
    let (store, _dir) = setup();
    let engine = Orchestrator::with_backend(store.clone(), Arc::new(FakeWorker));
    let sid = scope(&store, 60_000, 60_000);
    let task = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "写报告",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();

    for _ in 0..100 {
        engine.tick().unwrap();
        if store.get_task(&task.id).unwrap().unwrap().status == "verified" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let t = store.get_task(&task.id).unwrap().unwrap();
    assert_eq!(t.status, "verified");
    assert!(t.claim.is_some() && t.evidence.is_some());
    assert_eq!(
        t.artifacts
            .as_ref()
            .and_then(|a| a.as_array())
            .map(|a| a.len()),
        Some(1)
    );
    assert_eq!(t.verdict.as_deref(), Some("verified"));
    // parent_session_id 保留给「创建编排的会话」：派发不再用 worker 子会话覆写
    // （否则父会话进度通知会写进执行完即关闭的 worker 空壳会话）。
    assert_eq!(t.parent_session_id, None);

    engine.tick().unwrap();
    assert_eq!(store.get_scope(&sid).unwrap().unwrap().status, "done");
    let events = store.list_task_events("default", 100).unwrap();
    let claimed = events
        .iter()
        .find(|e| e.kind == "task.claimed")
        .expect("缺少 task.claimed");
    // worker 子会话 id 记入 claimed 事件 payload，追溯不丢；会话执行完收线。
    let worker_session = claimed
        .payload
        .as_ref()
        .and_then(|p| p.get("workerSessionId"))
        .and_then(|v| v.as_str())
        .expect("claimed 应记录 workerSessionId");
    let s = store.get_session(worker_session).unwrap().unwrap();
    assert_eq!(s.status, "ended");
    let verified = events
        .iter()
        .find(|e| e.kind == "task.verified")
        .expect("缺少 task.verified");
    assert_eq!(
        verified
            .payload
            .as_ref()
            .and_then(|p| p.get("harness"))
            .and_then(|v| v.as_str()),
        Some("llm")
    );
}

/// 回归（notify bug）：带父会话的任务经 worker 执行后，parent_session_id 必须保持
/// 指向创建编排的会话——父会话通知（orchestrator::notify）依赖它找回执会话。
#[tokio::test]
async fn dispatch_keeps_parent_session_for_notifications() {
    let (store, _dir) = setup();
    let engine = Orchestrator::with_backend(store.clone(), Arc::new(FakeWorker));
    // 配对约束（C4）：父会话只允许挂在 source=session 的编排下，不能复用 manual 夹具。
    let sid = store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "测试编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 5,
            concurrency: 3,
            budget: &json!({ "leaseMs": 60_000, "budgetMs": 60_000 }),
            source: "session",
            notify_session: None,
        })
        .unwrap()
        .id;
    let session = store
        .create_session("创建编排的会话", None, None, None, Some("default"), "main")
        .unwrap();
    let task = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "写报告",
            description: None,
            model: None,
            role: None,
            parent_session_id: Some(&session.id),
            kind: "llm",
            command: None,
        })
        .unwrap();

    for _ in 0..100 {
        engine.tick().unwrap();
        if store.get_task(&task.id).unwrap().unwrap().status == "verified" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let t = store.get_task(&task.id).unwrap().unwrap();
    assert_eq!(t.status, "verified");
    assert_eq!(t.parent_session_id.as_deref(), Some(session.id.as_str()));
    assert_eq!(
        store.get_session(&session.id).unwrap().unwrap().status,
        "active",
        "父会话不应被执行派发收线"
    );
}

/// 确定性 harness：执行结果 status=failed（如命令退出码非零）时，声明与证据齐备也不算通过。
#[test]
fn harness_rejects_failed_result_claim() {
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = scope(&store, 60_000, 60_000);
    let task = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "命令任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "command",
            command: Some("exit 3"),
        })
        .unwrap();
    engine.tick().unwrap(); // pending → running
    store
        .submit_claim(
            &task.id,
            &json!({"text":"命令失败（退出码 3）","source":"command","status":"failed"}),
            &json!([{"kind":"task_result","status":"failed"}]),
        )
        .unwrap();
    engine.tick().unwrap(); // verifying → harness：结果为 failed，不能进 verified
    let t = store.get_task(&task.id).unwrap().unwrap();
    assert_eq!(t.status, "failed");
    assert_eq!(t.verdict.as_deref(), Some("failed"));
}
