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

#[tokio::test]
async fn late_unknown_after_failed_clears_ledger_and_skips_retry_event() {
    // Arrange：任务已进 verifying 且账本有残留条目，随后被外部人工判 failed。
    let (store, _dir) = setup();
    let w = Arc::new(ScriptedVerifier::new(vec![]));
    let engine = Orchestrator::with_backend(store.clone(), w);
    let sid = scope(&store, 60_000, 60_000);
    let t = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "迟到未决任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    claim_into_verifying(&store, &t.id);
    let snap_task = store.get_task(&t.id).unwrap().unwrap();
    engine
        .verify_ledger
        .lock_recover()
        .insert(ledger_key(&t.id, snap_task.epoch), Default::default());
    assert!(
        store
            .finish_task_if_status(&t.id, "failed", Some("failed"), "verifying")
            .unwrap(),
        "外部应判 failed 成功"
    );

    // Act：迟到的 unknown 失败记录到达，此时 DB 已非 verifying。
    engine.record_verify_failure(&snap_task, "unknown", "迟到未决", Some("fake-model"));

    // Assert：不发任何重试/挂起事件，清掉残留账本，不覆盖 failed 终态。
    let events = store.list_task_events("default", 200).unwrap();
    let retry_events = events
        .iter()
        .filter(|e| e.kind == "task.verify_retry")
        .count();
    let stalled_events = events
        .iter()
        .filter(|e| e.kind == "task.verify_stalled")
        .count();
    assert_eq!(retry_events, 0, "迟到失败不应发 task.verify_retry 事件");
    assert_eq!(stalled_events, 0, "迟到失败不应发 task.verify_stalled 事件");
    assert!(
        engine
            .verify_ledger
            .lock_recover()
            .get(&ledger_key(&t.id, snap_task.epoch))
            .is_none(),
        "迟到失败应清掉该 epoch 的退避账本残留"
    );
    assert_eq!(
        store.get_task(&t.id).unwrap().unwrap().status, "failed",
        "迟到失败不得覆盖外部已判的 failed 终态"
    );
}

#[tokio::test]
async fn stale_epoch_failure_after_retry_does_not_pollute_current_verifying() {
    // Arrange：旧 epoch 进 verifying 后被人工判 failed 并 retry_task 重开，新 epoch 再次进 verifying。
    let (store, _dir) = setup();
    let w = Arc::new(ScriptedVerifier::new(vec![]));
    let engine = Orchestrator::with_backend(store.clone(), w);
    let sid = scope(&store, 60_000, 60_000);
    let t = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "旧 epoch 迟到失败任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    claim_into_verifying(&store, &t.id);
    let old_snap = store.get_task(&t.id).unwrap().unwrap();
    let old_epoch = old_snap.epoch;
    engine
        .verify_ledger
        .lock_recover()
        .insert(ledger_key(&t.id, old_epoch), Default::default());
    assert!(
        store
            .finish_task_if_status(&t.id, "failed", Some("failed"), "verifying")
            .unwrap(),
        "外部应判 failed 成功"
    );
    assert!(
        store.retry_task(&t.id).unwrap(),
        "failed 任务应可 retry_task 重开"
    );
    claim_into_verifying(&store, &t.id);

    // Act：旧 epoch 快照的迟到 unknown 失败记录到达，新 epoch 正在 verifying。
    engine.record_verify_failure(&old_snap, "unknown", "旧 epoch 迟到", None);

    // Assert：不发事件、不污染新旧账本，新 epoch 的 verifying 状态与 epoch 不受影响。
    let events = store.list_task_events("default", 200).unwrap();
    let retry_events = events
        .iter()
        .filter(|e| e.kind == "task.verify_retry")
        .count();
    let stalled_events = events
        .iter()
        .filter(|e| e.kind == "task.verify_stalled")
        .count();
    assert_eq!(retry_events, 0, "旧 epoch 迟到失败不应发 task.verify_retry 事件");
    assert_eq!(stalled_events, 0, "旧 epoch 迟到失败不应发 task.verify_stalled 事件");
    let ledger = engine.verify_ledger.lock_recover();
    assert!(
        ledger.get(&ledger_key(&t.id, old_epoch)).is_none(),
        "旧 epoch 的账本残留应被迟到守卫清掉"
    );
    assert!(
        ledger
            .get(&ledger_key(&t.id, old_epoch + 1))
            .is_none(),
        "迟到失败不得给新 epoch 写入退避账本"
    );
    drop(ledger);
    let cur = store.get_task(&t.id).unwrap().unwrap();
    assert_eq!(
        cur.status, "verifying",
        "旧 epoch 迟到失败不得打断新 epoch 的核对中状态"
    );
    assert_eq!(
        cur.epoch, old_epoch + 1,
        "当前任务应处于重开后的新 epoch"
    );
}

#[tokio::test]
async fn settle_verifying_after_external_failed_keeps_failed_and_clears_ledger() {
    // Arrange：任务进 verifying 且账本有残留条目，随后被外部人工判 failed。
    let (store, _dir) = setup();
    let w = Arc::new(ScriptedVerifier::new(vec![]));
    let engine = Orchestrator::with_backend(store.clone(), w);
    let sid = scope(&store, 60_000, 60_000);
    let t = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "迟到核对通过任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    claim_into_verifying(&store, &t.id);
    let snap_task = store.get_task(&t.id).unwrap().unwrap();
    let (raw_c, raw_e) = store.task_material_raw(&t.id).unwrap().unwrap();
    engine
        .verify_ledger
        .lock_recover()
        .insert(ledger_key(&t.id, snap_task.epoch), Default::default());
    assert!(
        store
            .finish_task_if_status(&t.id, "failed", Some("failed"), "verifying")
            .unwrap(),
        "外部应判 failed 成功"
    );

    // Act：迟到的核对通过收口到达，快照条件已不满足（Ok(false) 分支）。
    engine.settle_verifying(
        &snap_task,
        "verified",
        "迟到的核对通过",
        json!({"verdict": "pass"}),
        &format!("test-late-{}", t.id),
        (raw_c.as_deref(), raw_e.as_deref()),
    );

    // Assert：不覆盖 failed、不补发终态事件，且清掉残留账本。
    assert_eq!(
        store.get_task(&t.id).unwrap().unwrap().status, "failed",
        "迟到收口不得覆盖外部已判的 failed 终态"
    );
    let verified_events = store
        .list_task_events("default", 200)
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == "task.verified")
        .count();
    assert_eq!(verified_events, 0, "迟到收口不应补发 task.verified 事件");
    assert!(
        engine
            .verify_ledger
            .lock_recover()
            .get(&ledger_key(&t.id, snap_task.epoch))
            .is_none(),
        "Ok(false) 分支应清掉该 epoch 的退避账本残留"
    );
}

#[tokio::test]
async fn active_verifying_unknown_still_schedules_retry() {
    // Arrange：任务处于 verifying 且 epoch 一致，账本从零开始（正向防一刀切）。
    let (store, _dir) = setup();
    let w = Arc::new(ScriptedVerifier::new(vec![]));
    let engine = Orchestrator::with_backend(store.clone(), w);
    let sid = scope(&store, 60_000, 60_000);
    let t = store
        .create_task(TaskInput {
            scope_id: &sid,
            title: "活跃核对中任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .unwrap();
    claim_into_verifying(&store, &t.id);
    let snap_task = store.get_task(&t.id).unwrap().unwrap();

    // Act：活跃 verifying 状态下记录一次 unknown 失败。
    engine.record_verify_failure(&snap_task, "unknown", "证据不足", Some("fake-model"));

    // Assert：正常排入退避重试，账本 attempts=1 且未挂起，任务保持 verifying。
    let events = store.list_task_events("default", 200).unwrap();
    let retry_events = events
        .iter()
        .filter(|e| e.kind == "task.verify_retry")
        .count();
    let stalled_events = events
        .iter()
        .filter(|e| e.kind == "task.verify_stalled")
        .count();
    assert_eq!(retry_events, 1, "活跃 verifying 下 unknown 应发 1 条 task.verify_retry");
    assert_eq!(stalled_events, 0, "首次失败不应发 task.verify_stalled");
    let entry = engine
        .verify_ledger
        .lock_recover()
        .get(&ledger_key(&t.id, snap_task.epoch))
        .cloned();
    let entry = entry.expect("活跃 verifying 下应写入退避账本条目");
    assert_eq!(entry.attempts, 1, "账本 attempts 应为 1");
    assert!(!entry.stalled, "首次失败不应置 stalled");
    assert_eq!(
        store.get_task(&t.id).unwrap().unwrap().status, "verifying",
        "排入重试后任务应保持核对中状态"
    );
}
