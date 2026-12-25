//! ADR 0041 D3/D4 核对三态结算、退避挂起、重启账本与快照原子写（VT-08 ~ VT-15）。

use std::sync::Arc;
use std::time::Duration;

use serde_json::json;

use super::super::verify_policy::ledger_key;
use super::super::verify_policy::{can_dispatch_at, VerifyRetry};
use super::verifier_stub::{outcome, ScriptedVerifier};
use super::{scope, setup, Orchestrator, Store};
use crate::state::TaskInput;
use crate::sync_ext::MutexExt;
use crate::worker::VerifyVerdict;

fn verifying_llm(store: &Arc<Store>, sid: &str, title: &str) -> String {
    let now = chrono::Utc::now().timestamp_millis();
    let task = store
        .create_task(TaskInput {
            scope_id: sid,
            title,
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .expect("建任务");
    store
        .start_task(&task.id, now + 60_000, 60_000)
        .expect("置 running");
    assert!(
        store
            .submit_claim(
                &task.id,
                &json!({"status":"succeeded"}),
                &json!([{"kind":"task_result","summary":"证据"}])
            )
            .unwrap(),
        "提交后应进 verifying"
    );
    task.id
}

fn status_of(store: &Store, id: &str) -> String {
    store.get_task(id).unwrap().unwrap().status
}

fn event_count(store: &Store, kind: &str) -> usize {
    store
        .list_task_events("default", 500)
        .unwrap()
        .iter()
        .filter(|e| e.kind == kind)
        .count()
}

fn expire_backoff(engine: &Orchestrator, task_id: &str) {
    let prefix = format!("{task_id}:");
    for (key, entry) in engine.verify_ledger.lock_recover().iter_mut() {
        if key.starts_with(&prefix) {
            entry.next_at_ms = 0;
        }
    }
}

async fn pump(engine: &Arc<Orchestrator>) {
    engine.tick().unwrap();
    tokio::time::sleep(Duration::from_millis(10)).await;
}

async fn pump_until(engine: &Arc<Orchestrator>, cond: impl Fn() -> bool) -> bool {
    for _ in 0..100 {
        if cond() {
            return true;
        }
        pump(engine).await;
    }
    cond()
}

#[tokio::test]
async fn llm_fail_verdict_settles_failed_immediately_without_retry() {
    // Arrange
    let (store, _dir) = setup();
    let w = Arc::new(ScriptedVerifier::new(vec![
        Ok(outcome(VerifyVerdict::Fail, "关键指标未达标")),
        Ok(outcome(VerifyVerdict::Pass, "重试想翻案")),
    ]));
    let engine = Orchestrator::with_backend(store.clone(), w.clone());
    let sid = scope(&store, 60_000, 60_000);
    let id = verifying_llm(&store, &sid, "不达标任务");

    // Act
    let settled = pump_until(&engine, || status_of(&store, &id) == "failed").await;
    for _ in 0..5 {
        pump(&engine).await;
    }

    // Assert
    assert!(
        settled,
        "Fail 应立即判 failed，实际状态 {}",
        status_of(&store, &id)
    );
    assert_eq!(w.calls(), 1, "Fail 不重试，第二次脚本不得被消耗");
    assert_eq!(event_count(&store, "task.verify_retry"), 0);
    assert_eq!(event_count(&store, "task.failed"), 1);
}

#[tokio::test]
async fn unknown_and_err_backoff_then_stall_keeping_task_verifying() {
    // Arrange：第 1 次 Err（超时/端点抖动），第 2 次 Unknown，第 3 次 Err（非法输出）。
    let (store, _dir) = setup();
    let w = Arc::new(ScriptedVerifier::new(vec![
        Err(anyhow::anyhow!("上游空闲超时 120s")),
        Ok(outcome(VerifyVerdict::Unknown, "证据不足以判断")),
        Err(anyhow::anyhow!("模型输出非 JSON")),
    ]));
    let engine = Orchestrator::with_backend(store.clone(), w.clone());
    let sid = scope(&store, 60_000, 60_000);
    let id = verifying_llm(&store, &sid, "难以核对的任务");

    // Act 1：第一次 Err
    assert!(
        pump_until(&engine, || w.calls() >= 1).await,
        "第 1 次核对应已发起"
    );
    assert!(pump_until(&engine, || event_count(&store, "task.verify_retry") >= 1).await);
    assert_eq!(
        status_of(&store, &id),
        "verifying",
        "基础设施 Err 不得判任务 failed"
    );
    engine.tick().unwrap();
    assert_eq!(w.calls(), 1, "退避窗口内不得立即重试");

    // Act 2：越过退避，第二次 Unknown
    expire_backoff(&engine, &id);
    assert!(
        pump_until(&engine, || w.calls() >= 2).await,
        "退避到期后应重试第 2 次"
    );
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert_eq!(
        status_of(&store, &id),
        "verifying",
        "Unknown 不判失败也不放行"
    );
    assert_eq!(
        event_count(&store, "task.verify_stalled"),
        0,
        "未耗尽预算不应挂起告警"
    );

    // Act 3：越过退避，第三次仍失败 → 耗尽挂起
    expire_backoff(&engine, &id);
    assert!(pump_until(&engine, || event_count(&store, "task.verify_stalled") >= 1).await);
    assert_eq!(
        status_of(&store, &id),
        "verifying",
        "耗尽后保持 verifying 挂起（方案 A）"
    );

    // Act 4：即便强改 next_at_ms=0，stalled 标志也阻止无限重试
    expire_backoff(&engine, &id);
    for _ in 0..5 {
        pump(&engine).await;
    }
    assert_eq!(w.calls(), 3, "达到最大尝试次数后不再消耗模型调用");
    assert_eq!(
        event_count(&store, "task.verify_stalled"),
        1,
        "挂起事件只发一次"
    );
    assert_ne!(
        store.get_task(&id).unwrap().unwrap().verdict.as_deref(),
        Some("failed"),
        "挂起不等于任务判败"
    );
}

#[tokio::test]
async fn stalled_task_recovers_pass_after_engine_restart_with_single_stall_event() {
    // Arrange：engine1 三次 Unknown 挂起。
    let (store, _dir) = setup();
    let w1 = Arc::new(ScriptedVerifier::new(vec![
        Ok(outcome(VerifyVerdict::Unknown, "材料不完整")),
        Ok(outcome(VerifyVerdict::Unknown, "材料不完整")),
        Ok(outcome(VerifyVerdict::Unknown, "材料不完整")),
    ]));
    let engine1 = Orchestrator::with_backend(store.clone(), w1.clone());
    let sid = scope(&store, 60_000, 60_000);
    let id = verifying_llm(&store, &sid, "重启后复核");
    let stalled1 = pump_until(&engine1, || {
        expire_backoff(&engine1, &id);
        event_count(&store, "task.verify_stalled") >= 1
    })
    .await;
    assert!(stalled1, "前置：engine1 已进入挂起");
    assert_eq!(w1.calls(), 3, "挂起前恰好尝试 3 次");
    drop(engine1);

    // Act：重启新内核（内存账本清零），脚本返回 Pass。
    let w2 = Arc::new(ScriptedVerifier::new(vec![Ok(outcome(
        VerifyVerdict::Pass,
        "新端点恢复后核对通过",
    ))]));
    let engine2 = Orchestrator::with_backend(store.clone(), w2.clone());
    let recovered = pump_until(&engine2, || status_of(&store, &id) == "verified").await;

    // Assert：重启后给新机会恢复 verified；历史 stalled 事件仍只有 1 条（DB 去重）。
    assert!(recovered, "重启清零账本后首次核对即应能放行任务");
    assert_eq!(w2.calls(), 1, "重启后不受旧 stalled 内存标志阻塞");
    assert_eq!(event_count(&store, "task.verify_stalled"), 1);
}

#[test]
fn retry_ledger_lookup_uses_task_and_epoch_pair() {
    // Arrange：旧 epoch 已 stalled 的账本项。
    let mut map = std::collections::HashMap::new();
    map.insert(
        ledger_key("task-1", 1),
        VerifyRetry {
            attempts: 3,
            next_at_ms: 999_999,
            stalled: true,
        },
    );
    let now = 1_000;

    // Act + Assert
    assert!(
        !can_dispatch_at(map.get(&ledger_key("task-1", 1)), now),
        "同 epoch 已挂起不得再派发"
    );
    assert!(
        can_dispatch_at(map.get(&ledger_key("task-1", 2)), now),
        "新 epoch 不复用旧 epoch 的挂起账本"
    );
}

#[test]
fn late_snapshot_change_cannot_be_overwritten_by_inflight_verifier() {
    // Arrange：verifying 任务快照；核对期间先人工判 failed 或改变 epoch。
    let (store, _dir) = setup();
    let sid = scope(&store, 60_000, 60_000);
    let id = verifying_llm(&store, &sid, "并发收口保护");
    let (claim, evidence) = store.task_material_raw(&id).unwrap().unwrap();

    assert!(
        store
            .finish_task_if_status(&id, "failed", Some("failed"), "verifying")
            .unwrap(),
        "模拟人工先判 failed 成功"
    );

    // Act：迟到的核对模型 Pass 按旧快照收口。
    let wrote = store
        .finish_verifying_if_snapshot(
            &id,
            "verified",
            Some("verified"),
            store.get_task(&id).unwrap().unwrap().epoch,
            claim.as_deref(),
            evidence.as_deref(),
        )
        .unwrap();

    // Assert
    assert!(
        !wrote,
        "已非 verifying 的原子条件写返回 false 不覆盖人工结论"
    );
    assert_eq!(status_of(&store, &id), "failed");
}
