//! 输出投影：模型脱敏、任务结果分级截断、事件与知识目录裁剪。

use super::super::inspect::{
    metrics_view, parse_endpoints, parse_roles, task_result_view, task_view,
};
use super::super::inspect_catalog::parse_catalog;
use super::super::inspect_catalog_view::models_view;
use super::super::inspect_events::event_view;
use super::super::inspect_output::{
    project_catalog, sanitize_result_content, strip_internal_session_fields,
};
use serde_json::{json, Value};

fn wrapper() -> Value {
    json!({
        "projectId": "p1",
        "page": {
            "state": "current",
            "stamp": {"version": "v1", "effective_hash": "hash-should-not-leak"},
            "catalog": {
                "nodes": {
                    "public-node": {"title": "公开节点"},
                    "secret-node": {"title": "机密节点"}
                },
                "sentences": {
                    "s1": {
                        "node": "public-node",
                        "aspect": "api",
                        "value": "v",
                        "text": "公开结论一",
                        "limits": "仅限 p1",
                        "kind": "fact",
                        "origins": [{"reference": "src/secret.rs", "hash": "abc123"}],
                        "proof": {"evidence": "proof-secret", "path": "/home/me/secret"}
                    },
                    "s2": {
                        "node": "secret-node",
                        "aspect": "internal",
                        "value": "x",
                        "text": "不可外泄的结论",
                        "limits": "",
                        "kind": "fact"
                    }
                },
                "gaps": ["public-node", "secret-node"],
                "materials": {"public-node": [{"path": "/secret/file.rs"}]}
            }
        }
    })
}

#[test]
fn models_view_never_exposes_urls_or_keys() {
    let raw = json!({
        "endpoints": [{
            "id": "ep1", "name": "local", "base_url": "http://secret-host/v1",
            "api_key_ref": "keychain:my-key", "models": ["m1"], "is_default": true
        }]
    });
    let eps = parse_endpoints(&raw);
    let roles = parse_roles(&json!({}));
    let catalog = parse_catalog(&raw);
    let view = models_view(&eps, &roles, &catalog, &["ep1".to_string()], &[]);
    let text = view.to_string();
    assert!(!text.contains("secret-host"), "不得泄露模型地址: {text}");
    assert!(!text.contains("keychain"), "不得泄露密钥引用: {text}");
    assert_eq!(view["endpoints"][0]["local"], json!(true));
    assert_eq!(view["localOnlyReady"], json!(true));
    assert_eq!(view["defaultEndpointId"], json!("ep1"));
}

#[test]
fn project_catalog_strips_internal_evidence_and_hidden_nodes() {
    let out = project_catalog(
        &wrapper(),
        "p1",
        "spec1",
        &["public-node".to_string()],
        4096,
    );
    let text = out.to_string();
    for leaked in [
        "secret-node",
        "不可外泄",
        "src/secret.rs",
        "abc123",
        "proof-secret",
        "/home/me/secret",
        "hash-should-not-leak",
        "materials",
        "origins",
        "proof",
    ] {
        assert!(!text.contains(leaked), "输出泄露了 {leaked}: {text}");
    }
    assert_eq!(out["state"], json!("current"));
    assert_eq!(out["sentences"].as_array().map(Vec::len), Some(1));
    assert_eq!(out["sentences"][0]["id"], json!("s1"));
    assert_eq!(out["sentences"][0]["limits"], json!("仅限 p1"));
    assert_eq!(out["gaps"], json!(["public-node"]));
    assert_eq!(out["truncated"], json!(false));
    let sentence_keys: Vec<&String> = out["sentences"][0]
        .as_object()
        .expect("句子应为对象")
        .keys()
        .collect();
    assert_eq!(
        sentence_keys.len(),
        7,
        "公开句子只保留白名单字段: {sentence_keys:?}"
    );
}

#[test]
fn project_catalog_truncates_when_budget_too_small() {
    let out = project_catalog(&wrapper(), "p1", "spec1", &["public-node".to_string()], 256);
    assert_eq!(out["truncated"], json!(true));
    assert_eq!(
        out["sentences"].as_array().map(Vec::len),
        Some(0),
        "预算不足时整条句子丢弃而不是半截输出"
    );
    let bytes = out["returnedBytes"].as_u64().unwrap_or(u64::MAX);
    assert!(
        bytes <= 256,
        "returnedBytes 计的是整个响应体积，必须落在 maxBytes 之内: {bytes} / {out}"
    );
}

#[test]
fn project_catalog_missing_release_is_empty_and_leaks_nothing() {
    let w = json!({"page": {"state": "empty"}});
    let out = project_catalog(&w, "p1", "spec1", &["public-node".to_string()], 4096);
    assert_eq!(out["state"], json!("empty"));
    assert_eq!(out["sentences"], json!([]));
    assert_eq!(out["gaps"], json!([]));
}

#[test]
fn task_result_view_omits_artifacts_first_when_over_limit() {
    let task = json!({
        "id": "t1", "scope_id": "w1", "title": "task", "status": "verified",
        "epoch": 2, "verdict": "verified", "claim": {"summary": "ok"},
        "evidence": ["e1"], "updated_at": 100,
        "artifacts": ["x".repeat(500), "y".repeat(500)]
    });
    let out = task_result_view(&task, 800);
    assert_eq!(out["truncated"], json!(true));
    assert_eq!(out["artifacts"]["omitted"], json!(true));
    assert_eq!(out["artifacts"]["count"], json!(2));
    assert_eq!(out["claim"], json!({"summary": "ok"}));
}

#[test]
fn task_result_view_degrades_to_minimal_metadata_under_tiny_budget() {
    let task = json!({
        "id": "t1", "scope_id": "w1", "title": "task", "status": "failed",
        "epoch": 1, "claim": "c".repeat(3000), "evidence": "e".repeat(3000),
        "artifacts": [], "updated_at": 1
    });
    let out = task_result_view(&task, 200);
    assert_eq!(out["taskId"], json!("t1"));
    assert_eq!(out["truncated"], json!(true));
    assert!(out.get("claim").is_none(), "极小预算下不保留 claim 原文");
    assert!(
        out.get("evidence").is_none(),
        "极小预算下不保留 evidence 原文"
    );
    assert!(out.to_string().len() < 200, "最小形态应小于上限");
}

#[test]
fn event_view_strips_worker_session_id_recursively() {
    let event = json!({
        "seq": 7, "type": "task.claimed", "category": "control", "message": "m",
        "scope_id": "w1", "task_id": "t1", "at": 123,
        "payload": {"workerSessionId": "sess-secret", "nested": [{"workerSessionId": "x", "keep": 1}]}
    });
    let view = event_view(&event);
    let text = view.to_string();
    assert!(!text.contains("sess-secret"), "不得泄露内部会话 id: {text}");
    assert!(!text.contains("workerSessionId"), "{text}");
    assert_eq!(view["payload"]["nested"][0]["keep"], json!(1));
    assert_eq!(view["seq"], json!(7));
}

#[test]
fn strip_internal_session_fields_handles_top_level_object() {
    let mut payload = json!({"workerSessionId": "s", "model": "m"});
    strip_internal_session_fields(&mut payload);
    assert_eq!(payload, json!({"model": "m"}));
}

#[test]
fn task_view_reports_waiting_for_local_human_steps() {
    let approval = task_view(&json!({"id": "t1", "status": "awaiting"}));
    assert_eq!(approval["waitingFor"], json!("approval"));
    assert_eq!(approval["terminal"], json!(false));
    let human = task_view(&json!({"id": "t2", "status": "awaiting_input"}));
    assert_eq!(human["waitingFor"], json!("human_input"));
    let paused = task_view(&json!({"id": "t3", "status": "paused"}));
    assert_eq!(paused["waitingFor"], json!("local_resume"));
    let running = task_view(&json!({"id": "t4", "status": "running"}));
    assert!(
        running.get("waitingFor").is_none(),
        "普通运行态不应伪造等待原因"
    );
}

#[test]
fn metrics_view_aggregates_usage_and_marks_missing_as_unknown() {
    let task = json!({
        "epoch": 2, "created_at": 1000, "updated_at": 4500,
        "evidence": [{
            "kind": "task_result",
            "data": {
                "endpoint": "local-ep",
                "usage": {"prompt_tokens": 120, "completion_tokens": 30, "total_tokens": 150}
            }
        }]
    });
    let m = metrics_view(&task, &["local-ep".to_string()]);
    assert_eq!(m["inputTokens"], json!(120));
    assert_eq!(m["outputTokens"], json!(30));
    assert_eq!(m["totalTokens"], json!(150));
    assert_eq!(m["modelCalls"], json!(1));
    assert_eq!(m["localModelCalls"], json!(1));
    assert_eq!(m["attempts"], json!(2));
    assert_eq!(m["retries"], json!(1));
    assert_eq!(m["elapsedMs"], json!(3500));
    assert_eq!(m["verificationTokens"], json!("unknown"));

    let empty = metrics_view(&json!({"epoch": 1, "created_at": 0, "updated_at": 0}), &[]);
    assert_eq!(empty["inputTokens"], json!("unknown"));
    assert_eq!(empty["modelCalls"], json!("unknown"));
    assert_eq!(empty["elapsedMs"], json!("unknown"));
}

#[test]
fn sanitize_result_content_redacts_paths_and_internal_fields() {
    let raw = json!({
        "text": "见 C:\\Users\\dev\\secret.txt 和 /home/me/notes.md",
        "nested": [{"workerSessionId": "sess-1", "endpoint": "hidden-ep", "keep": "ok"}]
    });
    let out = sanitize_result_content(&raw);
    let text = out.to_string();
    assert!(!text.contains("secret.txt"), "{text}");
    assert!(!text.contains("/home/me"), "{text}");
    assert!(!text.contains("sess-1"), "{text}");
    assert!(!text.contains("hidden-ep"), "{text}");
    assert_eq!(out["nested"][0]["keep"], json!("ok"));
    assert!(text.contains("<redacted-path>"), "{text}");
}
