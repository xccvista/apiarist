//! ADR 0041 D7：核对模型解析链（review 角色绑定、回退标注、protected 指纹保护、can_verify）。

use super::{task, temp_store};
use crate::models::ModelManager;
use crate::permission::Broker;
use crate::settings_roles;
use crate::state::{ScopeInput, Store};
use crate::worker::{LlmWorker, WorkerBackend};
use serde_json::{json, Value};
use std::sync::Arc;

fn review_binding(model: &str) -> Value {
    json!({
        "version": 1,
        "roles": [{
            "role": "review",
            "name_zh": "复核",
            "model": model,
            "prompt": "独立复核证据与任务要求。",
            "source": "imported"
        }]
    })
}

fn make_worker(store: &Arc<Store>, models: Arc<ModelManager>) -> LlmWorker {
    let broker = Arc::new(Broker::with_store(store.clone()));
    let mcp = Arc::new(crate::mcp::McpRegistry::with_store(
        vec![],
        broker.clone(),
        Some(store.clone()),
    ));
    LlmWorker::new(crate::agent::AgentRuntime::new(
        store.clone(),
        models,
        broker,
        mcp,
        crate::agent::ProviderOverrides::default(),
    ))
}

fn seed_two_endpoints(models: &ModelManager) {
    models
        .upsert(
            "ep-author",
            "作者默认端点",
            "http://127.0.0.1:1",
            None,
            &["author-model".to_string()],
            true,
        )
        .unwrap();
    models
        .upsert(
            "ep-review",
            "核对端点",
            "http://127.0.0.1:2",
            None,
            &["review-model".to_string()],
            false,
        )
        .unwrap();
}

#[test]
fn review_binding_resolves_distinct_model_and_marks_independence_by_author() {
    // Arrange
    let (_dir, store) = temp_store();
    let models = Arc::new(ModelManager::new(store.clone()));
    seed_two_endpoints(&models);
    settings_roles::set(&store, &review_binding("review-model"), "tester", "client").unwrap();
    let w = make_worker(&store, models);

    // Act 1：作者模型与核对模型不同。
    let mut t = task();
    t.claim = Some(json!({"status": "succeeded", "model": "author-model"}));
    let route = w.resolve_for_verify(&t).expect("review 绑定可用应解析成功");

    // Assert 1
    assert_eq!(route.model, "review-model");
    assert_eq!(route.endpoint.id, "ep-review");
    assert!(route.independent, "核对模型≠作者模型应标 independent=true");
    assert!(route.review_fallback_reason.is_none());
    assert!(w.can_verify(&t));

    // Act 2：作者恰好也用了 review-model（同模型自审）。
    t.claim = Some(json!({"status": "succeeded", "model": "review-model"}));
    let same = w.resolve_for_verify(&t).expect("解析成功");

    // Assert 2
    assert_eq!(same.model, "review-model");
    assert!(!same.independent, "同模型核对必须标 independent=false");
    assert!(
        same.review_fallback_reason.is_none(),
        "同模型不是解析失败回退"
    );

    // 作者模型未知（无 claim.model 且无 task.model）时视为独立端点核对，可用。
    t.claim = Some(json!({"status": "succeeded"}));
    assert!(w.resolve_for_verify(&t).unwrap().independent);
}

#[test]
fn unavailable_review_binding_falls_back_to_task_chain_with_reason() {
    // Arrange：review 绑定指向不存在的模型，任务有明确模型与默认端点。
    let (_dir, store) = temp_store();
    let models = Arc::new(ModelManager::new(store.clone()));
    seed_two_endpoints(&models);
    settings_roles::set(&store, &review_binding("no-such-model"), "tester", "client").unwrap();
    let w = make_worker(&store, models);
    let mut t = task();
    t.model = Some("author-model".into());

    // Act
    let route = w
        .resolve_for_verify(&t)
        .expect("应回退 resolve_for 而非报错中断");

    // Assert
    assert_eq!(route.model, "author-model", "回退到任务解析链解析结果");
    assert!(!route.independent, "回退后强制 independent=false");
    let reason = route.review_fallback_reason.expect("回退原因必须写入事件");
    assert!(
        reason.contains("no-such-model"),
        "原因须指出失败的绑定模型: {reason}"
    );
    assert!(w.can_verify(&t), "回退模型可用时仍具备核对能力");
}

#[test]
fn can_verify_false_when_no_model_can_resolve_at_all() {
    // Arrange：库内没有任何端点，也没有 review 绑定。
    let (_dir, store) = temp_store();
    let models = Arc::new(ModelManager::new(store.clone()));
    let w = make_worker(&store, models);
    let t = task();

    // Act + Assert
    assert!(
        !w.can_verify(&t),
        "无任何可解析核对模型时 can_verify 必须为 false"
    );
    assert!(w.resolve_for_verify(&t).is_err());
}

#[test]
fn protected_scope_ignores_review_binding_to_preserve_grant_fingerprint() {
    // Arrange：真实 scope + kn_scope_grants revision=1 使 protected() 为真，同时配 review 绑定。
    let (_dir, store) = temp_store();
    let sc = store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "受保护知识编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 2,
            concurrency: 1,
            budget: &json!({}),
            source: "manual",
            notify_session: None,
        })
        .unwrap();
    store
        .conn()
        .execute(
            "INSERT INTO kn_scope_grants(scope_id, revision, receiver, decision, limits_json) VALUES (?1, 1, 'r', 'allow', '{}')",
            rusqlite::params![sc.id],
        )
        .unwrap();
    assert!(
        crate::knowledge::delivery::scope::protected(&store, &sc.id).unwrap(),
        "前置：插入授权后 scope 应为 protected"
    );
    let models = Arc::new(ModelManager::new(store.clone()));
    seed_two_endpoints(&models);
    settings_roles::set(&store, &review_binding("review-model"), "tester", "client").unwrap();
    let w = make_worker(&store, models);
    let mut t: crate::state::TaskRow = task();
    t.scope_id = sc.id.clone();
    t.model = Some("author-model".into());

    // Act
    let route = w
        .resolve_for_verify(&t)
        .expect("protected 走 resolve_for 成功");

    // Assert：protected 忽略 review 绑定模型，防止授权接收端指纹不匹配导致 Review 拒绝。
    assert_eq!(
        route.model, "author-model",
        "protected 不得切到未授权接收端的 review 模型"
    );
    assert!(!route.independent);
    assert!(route.review_fallback_reason.is_none());
    assert!(w.can_verify(&t));
}

#[test]
fn no_review_binding_uses_resolve_for_and_marks_not_independent() {
    // Arrange
    let (_dir, store) = temp_store();
    let models = Arc::new(ModelManager::new(store.clone()));
    seed_two_endpoints(&models);
    let w = make_worker(&store, models);
    let mut t = task();
    t.model = Some("author-model".into());

    // Act
    let route = w.resolve_for_verify(&t).unwrap();

    // Assert
    assert_eq!(route.model, "author-model");
    assert!(
        !route.independent,
        "未配独立 review 角色时不能宣称 independent"
    );
    assert!(route.review_fallback_reason.is_none());

    // 显式绑定 model=""（如内置默认 review 项）同样走 resolve_for 且不标 independent。
    settings_roles::set(&store, &review_binding(""), "tester", "client").unwrap();
    let empty = w.resolve_for_verify(&t).unwrap();
    assert_eq!(empty.model, "author-model");
    assert!(!empty.independent);
    assert!(empty.review_fallback_reason.is_none());
}
