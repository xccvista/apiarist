//! ADR 0041 D3 / VT-12：旧 epoch 挂起账本不阻塞人工重开后的新 epoch 核对（同一内存账本）。

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

use super::super::verify_policy::ledger_key;
use super::verifier_stub::{outcome, ScriptedVerifier};
use super::{scope, setup, Orchestrator, Store};
use crate::state::TaskInput;
use crate::sync_ext::MutexExt;
use crate::worker::VerifyVerdict;

fn claim_into_verifying(store: &Store, id: &str) {
    store
        .start_task(id, chrono::Utc::now().timestamp_millis() + 60_000, 60_000)
        .unwrap();
    assert!(
        store
            .submit_claim(
                id,
                &json!({"status": "succeeded"}),
                &json!([{"kind": "task_result"}])
            )
            .unwrap(),
        "提交应进入 verifying"
    );
}

async fn pump_until(engine: &Arc<Orchestrator>, cond: impl Fn() -> bool) -> bool {
    for _ in 0..120 {
        if cond() {
            return true;
        }
        engine.tick().unwrap();
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    cond()
}

#[tokio::test]
async fn new_epoch_verifies_despite_stalled_old_epoch_in_same_ledger() {
    // Arrange：同一内核实例，前 3 次核对 Unknown 使旧 epoch 挂起，第 4 次脚本返回 Pass。
    let (store, _dir) = setup();
    let w = Arc::new(ScriptedVerifier::new(vec![
        Ok(outcome(VerifyVerdict::Unknown, "证据不足")),
        Ok(outcome(VerifyVerdict::Unknown, "证据不足")),
        Ok(outcome(VerifyVerdict::Unknown, "证据不足")),
        Ok(outcome(VerifyVerdict::Pass, "重开后材料充分")),
    ]));
    let engine = Orchestrator::with_backend(store.clone(), w.clone());
    let sid = scope(&store, 60_000, 60_000);
    let t = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "跨 epoch 恢复任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    claim_into_verifying(&store, &t.id);
    let old_epoch = store.get_task(&t.id).unwrap().unwrap().epoch;

    let stalled = pump_until(&engine, || {
        let prefix = format!("{}:", t.id);
        for (k, entry) in engine.verify_ledger.lock_recover().iter_mut() {
            if k.starts_with(&prefix) {
                entry.next_at_ms = 0;
            }
        }
        store
            .list_task_events("default", 100)
            .unwrap()
            .iter()
            .any(|e| e.kind == "task.verify_stalled")
    })
    .await;
    assert!(stalled, "前置：旧 epoch 已耗尽重试并挂起");
    assert_eq!(
        engine
            .verify_ledger
            .lock_recover()
            .get(&ledger_key(&t.id, old_epoch))
            .map(|r| r.stalled),
        Some(true),
        "旧 epoch 在内存账本里保持 stalled"
    );

    // Act：人工先判 failed（verifying 允许判 failed），再走 retry_task 重开进入新 epoch 并提交新材料。
    assert!(store
        .finish_task_if_status(&t.id, "failed", Some("failed"), "verifying")
        .unwrap());
    assert!(
        store.retry_task(&t.id).unwrap(),
        "failed 任务可 retry_task 重开"
    );
    let retried = store.get_task(&t.id).unwrap().unwrap();
    assert_eq!(retried.status, "pending");
    assert_eq!(retried.epoch, old_epoch + 1, "重开后 epoch 自增");
    claim_into_verifying(&store, &t.id);

    // 不清空内存账本、不重置旧 epoch 条目，直接跑核对。
    let verified = pump_until(&engine, || {
        store.get_task(&t.id).unwrap().unwrap().status == "verified"
    })
    .await;

    // Assert
    assert!(
        verified,
        "新 epoch 应正常派发核对并通过，不受旧 stalled 账本阻塞"
    );
    assert_eq!(w.calls(), 4, "旧 epoch 恰好 3 次、新 epoch 1 次即通过");
    let stall_events = store
        .list_task_events("default", 100)
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == "task.verify_stalled")
        .count();
    assert_eq!(stall_events, 1, "旧 epoch 挂起事件只有 1 条");
}
