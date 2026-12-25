//! ADR 0041 D1/D2 机器硬门禁与无核对模型挂起边界（VT-01 ~ VT-07）。

use std::sync::Arc;
use std::time::Duration;

use serde_json::{json, Value};

use super::verifier_stub::{outcome, ScriptedVerifier};
use super::{scope, setup, Orchestrator, Store};
use crate::state::TaskInput;
use crate::worker::VerifyVerdict;

fn verifying_task(
    store: &Arc<Store>,
    sid: &str,
    kind: &str,
    title: &str,
    claim: &Value,
    evidence: &Value,
) -> String {
    let now = chrono::Utc::now().timestamp_millis();
    let task = store
        .create_task(TaskInput {
            scope_id: sid,
            title,
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind,
            command: if kind == "command" {
                Some("exit 7")
            } else {
                None
            },
        })
        .expect("创建任务");
    store
        .start_task(&task.id, now + 60_000, 60_000)
        .expect("启动任务进入 running");
    assert!(
        store
            .submit_claim(&task.id, claim, evidence)
            .expect("提交材料写入"),
        "running 任务提交材料应进入 verifying"
    );
    task.id
}

fn status_of(store: &Store, id: &str) -> String {
    store.get_task(id).unwrap().unwrap().status
}

fn events_of_kind(store: &Store, kind: &str) -> Vec<serde_json::Value> {
    store
        .list_task_events("default", 500)
        .unwrap()
        .into_iter()
        .filter(|e| e.kind == kind)
        .filter_map(|e| e.payload)
        .collect()
}

#[test]
fn command_nonzero_exit_fails_machine_gate_without_calling_llm() {
    // Arrange：命令退出码非零但 claim 自述 succeeded、LLM 脚本也是 Pass。
    let (store, _dir) = setup();
    let w = Arc::new(ScriptedVerifier::new(vec![Ok(outcome(
        VerifyVerdict::Pass,
        "模型试图放行",
    ))]));
    let engine = Orchestrator::with_backend(store.clone(), w.clone());
    let sid = scope(&store, 60_000, 60_000);
    let id = verifying_task(
        &store,
        &sid,
        "command",
        "跑单测",
        &json!({"status": "succeeded"}),
        &json!([{"kind":"task_result","status":"succeeded","data":{"exit_code":7,"timed_out":false}}]),
    );

    // Act
    engine.tick().unwrap();

    // Assert
    assert_eq!(
        status_of(&store, &id),
        "failed",
        "退出码非零必须硬判 failed"
    );
    assert_eq!(w.calls(), 0, "机器硬门禁已拒，绝不能再花模型调用给翻案机会");
    let failed = events_of_kind(&store, "task.failed");
    assert_eq!(failed.len(), 1);
    assert_eq!(
        failed[0]["machineGate"],
        json!(true),
        "失败事件应标机器门禁来源"
    );
    assert_eq!(failed[0]["verdict"], json!("fail"));
}

#[test]
fn command_timeout_and_top_level_exit_code_fail_deterministically() {
    // Arrange：覆盖超时标记在 data 层、退出码在顶层的两种证据形态。
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = scope(&store, 60_000, 60_000);
    let timeout_id = verifying_task(
        &store,
        &sid,
        "command",
        "超时的命令",
        &json!({"status": "succeeded"}),
        &json!([{"kind":"task_result","data":{"exit_code":null,"timed_out":true}}]),
    );
    let exit_id = verifying_task(
        &store,
        &sid,
        "command",
        "顶层退出码非零",
        &json!({"status": "succeeded"}),
        &json!([{"kind":"task_result","exit_code":2}]),
    );

    // Act
    engine.tick().unwrap();

    // Assert
    assert_eq!(status_of(&store, &timeout_id), "failed", "命令超时一律失败");
    assert_eq!(
        status_of(&store, &exit_id),
        "failed",
        "顶层 exit_code 非零也失败"
    );
    assert!(events_of_kind(&store, "task.verified").is_empty());
}

#[test]
fn claim_failed_or_empty_evidence_rejected_before_llm_even_when_model_says_pass() {
    // Arrange：claim.status=failed 与空证据两类硬拒。
    let (store, _dir) = setup();
    let w = Arc::new(ScriptedVerifier::new(vec![Ok(outcome(
        VerifyVerdict::Pass,
        "自述看着不错",
    ))]));
    let engine = Orchestrator::with_backend(store.clone(), w.clone());
    let sid = scope(&store, 60_000, 60_000);
    let claim_failed = verifying_task(
        &store,
        &sid,
        "llm",
        "自述失败任务",
        &json!({"status": "failed", "summary": "运行报错"}),
        &json!([{"kind":"file"}]),
    );
    let empty_ev = verifying_task(
        &store,
        &sid,
        "llm",
        "空证据任务",
        &json!({"status": "succeeded"}),
        &json!([]),
    );

    // Act
    engine.tick().unwrap();

    // Assert
    assert_eq!(status_of(&store, &claim_failed), "failed");
    assert_eq!(status_of(&store, &empty_ev), "failed");
    assert_eq!(w.calls(), 0, "结构硬门禁先于 LLM 核对");
}

#[test]
fn command_exit_zero_verifies_deterministically_without_model() {
    // Arrange：无 worker 内核，命令退出码 0。
    let (store, _dir) = setup();
    let engine = Orchestrator::new(store.clone());
    let sid = scope(&store, 60_000, 60_000);
    let id = verifying_task(
        &store,
        &sid,
        "command",
        "echo ok",
        &json!({"status": "succeeded"}),
        &json!([{"kind":"task_result","data":{"exit_code":0,"timed_out":false}}]),
    );

    // Act
    engine.tick().unwrap();
    engine.tick().unwrap();

    // Assert
    assert_eq!(status_of(&store, &id), "verified");
    assert_eq!(
        store.get_scope(&sid).unwrap().unwrap().status,
        "done",
        "命令确定性核对通过后编排正常收敛"
    );
    let verified = events_of_kind(&store, "task.verified");
    assert_eq!(verified.len(), 1);
    assert_eq!(verified[0]["harness"], json!("deterministic"));
}

#[tokio::test]
async fn llm_without_can_verify_holds_verifying_and_resumes_once_verifier_ready() {
    // Arrange：核对端点暂不可用（can_verify=false），任务已提交合法材料。
    let (store, _dir) = setup();
    let w = Arc::new(ScriptedVerifier::new(vec![Ok(outcome(
        VerifyVerdict::Pass,
        "独立复核通过",
    ))]));
    w.set_can_verify(false);
    let engine = Orchestrator::with_backend(store.clone(), w.clone());
    let sid = scope(&store, 60_000, 60_000);
    let id = verifying_task(
        &store,
        &sid,
        "llm",
        "写方案",
        &json!({"status": "succeeded", "summary": "已写好"}),
        &json!([{"kind":"task_result","summary":"产物正文"}]),
    );

    // Act 1：端点未就绪，连跑 4 次 tick。
    for _ in 0..4 {
        engine.tick().unwrap();
    }

    // Assert 1：不判过也不判败，事件幂等。
    assert_eq!(
        status_of(&store, &id),
        "verifying",
        "端点不可用不得 fail-open"
    );
    assert_eq!(w.calls(), 0, "can_verify=false 时不得调用模型核对");
    assert_eq!(
        events_of_kind(&store, "task.verify_waiting").len(),
        1,
        "等待事件按 (task, epoch) 去重为一条"
    );

    // Act 2：核对端点恢复。
    w.set_can_verify(true);
    for _ in 0..100 {
        engine.tick().unwrap();
        if status_of(&store, &id) == "verified" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    // Assert 2
    assert_eq!(
        status_of(&store, &id),
        "verified",
        "恢复后应完成 LLM 核对放行"
    );
    assert_eq!(w.calls(), 1);
}
