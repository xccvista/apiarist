//! ADR 0041 D3 / VT-12：旧 epoch 挂起账本不阻塞人工重开后的新 epoch 核对（同一内存账本）。

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

use super::super::verify_policy::ledger_key;
use super::verifier_stub::{outcome, ScriptedVerifier};
use super::{scope, setup, Orchestrator, Store};
use crate::state::{TaskInput, TaskRow};
use crate::sync_ext::MutexExt;
use crate::testkit::TempDir;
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

fn new_verifying(title: &str) -> (Arc<Store>, Arc<Orchestrator>, TaskRow, TempDir) {
    let (store, dir) = setup();
    let w = Arc::new(ScriptedVerifier::new(vec![]));
    let engine = Orchestrator::with_backend(store.clone(), w);
    let sid = scope(&store, 60_000, 60_000);
    let t = store
        .create_task(TaskInput {
            scope_id: &sid,
            title,
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    claim_into_verifying(&store, &t.id);
    let snap = store.get_task(&t.id).unwrap().unwrap();
    (store, engine, snap, dir)
}

fn status_of(store: &Store, id: &str) -> String {
    store.get_task(id).unwrap().unwrap().status
}

fn ev_count(store: &Store, kind: &str) -> usize {
    store
        .list_task_events("default", 200)
        .unwrap()
        .iter()
        .filter(|e| e.kind == kind)
        .count()
}

#[tokio::test]
async fn late_unknown_after_failed_clears_ledger_and_skips_retry_event() {
    let (store, engine, snap, _dir) = new_verifying("迟到未决");
    let key = ledger_key(&snap.id, snap.epoch);
    engine
        .verify_ledger
        .lock_recover()
        .insert(key.clone(), Default::default());
    assert!(
        store
            .finish_task_if_status(&snap.id, "failed", Some("failed"), "verifying")
            .unwrap(),
        "外部判 failed 应成功"
    );

    engine.record_verify_failure(&snap, "unknown", "迟到未决", Some("fake-model"));

    assert_eq!(
        ev_count(&store, "task.verify_retry"),
        0,
        "已判 failed 禁发 retry"
    );
    assert_eq!(
        ev_count(&store, "task.verify_stalled"),
        0,
        "不应发 verify_stalled"
    );
    assert!(
        engine.verify_ledger.lock_recover().get(&key).is_none(),
        "账本键应已清"
    );
    assert_eq!(status_of(&store, &snap.id), "failed", "终态仍为 failed");
}

#[tokio::test]
async fn stale_epoch_failure_after_retry_does_not_pollute_current_verifying() {
    let (store, engine, old_snap, _dir) = new_verifying("旧 epoch 迟到");
    let old_epoch = old_snap.epoch;
    engine
        .verify_ledger
        .lock_recover()
        .insert(ledger_key(&old_snap.id, old_epoch), Default::default());
    assert!(
        store
            .finish_task_if_status(&old_snap.id, "failed", Some("failed"), "verifying")
            .unwrap(),
        "判 failed"
    );
    assert!(store.retry_task(&old_snap.id).unwrap(), "重开");
    claim_into_verifying(&store, &old_snap.id);

    engine.record_verify_failure(&old_snap, "unknown", "旧 epoch 迟到", None);

    assert_eq!(ev_count(&store, "task.verify_retry"), 0, "无 retry");
    assert_eq!(ev_count(&store, "task.verify_stalled"), 0, "无 stalled");
    {
        let l = engine.verify_ledger.lock_recover();
        assert!(
            l.get(&ledger_key(&old_snap.id, old_epoch)).is_none(),
            "旧账本键应被清"
        );
        assert!(
            l.get(&ledger_key(&old_snap.id, old_epoch + 1)).is_none(),
            "新账本不得写入"
        );
    }
    let cur = store.get_task(&old_snap.id).unwrap().unwrap();
    assert_eq!(cur.status, "verifying", "新 epoch 仍在 verifying");
    assert_eq!(cur.epoch, old_epoch + 1, "epoch 为 new");
}

#[tokio::test]
async fn settle_verifying_after_external_failed_keeps_failed_and_clears_ledger() {
    let (store, engine, snap, _dir) = new_verifying("迟到收口");
    let key = ledger_key(&snap.id, snap.epoch);
    let (raw_c, raw_e) = store.task_material_raw(&snap.id).unwrap().unwrap();
    engine
        .verify_ledger
        .lock_recover()
        .insert(key.clone(), Default::default());
    assert!(
        store
            .finish_task_if_status(&snap.id, "failed", Some("failed"), "verifying")
            .unwrap(),
        "判 failed"
    );

    engine.settle_verifying(
        &snap,
        "verified",
        "迟到的核对通过",
        json!({"verdict": "pass"}),
        &format!("test-late-{}", snap.id),
        (raw_c.as_deref(), raw_e.as_deref()),
    );

    assert_eq!(status_of(&store, &snap.id), "failed", "不得覆盖外部 failed");
    assert_eq!(ev_count(&store, "task.verified"), 0, "不得发 task.verified");
    assert!(
        engine.verify_ledger.lock_recover().get(&key).is_none(),
        "Ok(false) 须清账"
    );
}

#[tokio::test]
async fn active_verifying_unknown_still_schedules_retry() {
    let (store, engine, snap, _dir) = new_verifying("正常核对中");
    let key = ledger_key(&snap.id, snap.epoch);

    engine.record_verify_failure(&snap, "unknown", "证据不足", Some("fake-model"));

    assert_eq!(
        ev_count(&store, "task.verify_retry"),
        1,
        "应发恰好 1 条 verify_retry"
    );
    assert_eq!(
        ev_count(&store, "task.verify_stalled"),
        0,
        "不应发 verify_stalled"
    );
    let l = engine.verify_ledger.lock_recover();
    let entry = l.get(&key).expect("账本项应存在");
    assert_eq!(entry.attempts, 1, "attempts 应为 1");
    assert!(!entry.stalled, "不应 stalled");
    drop(l);
    assert_eq!(
        status_of(&store, &snap.id),
        "verifying",
        "状态仍为 verifying"
    );
}
