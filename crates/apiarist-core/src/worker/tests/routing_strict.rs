//! 严格解析（模型目录 ADR 0040）：指定/绑定模型不可用或已下线时显式报错，
//! 默认路由优先取显式 `default_model`，不可用同样报错，不静默回落。

use super::{temp_store, test_runtime};
use crate::models::ModelManager;
use crate::state::TaskInput;
use crate::worker::LlmWorker;
use std::sync::Arc;

fn seed_default_endpoint(store: &Arc<crate::state::Store>, models: &[&str]) -> ModelManager {
    let models_mgr = ModelManager::new(store.clone());
    let owned: Vec<String> = models.iter().map(|m| m.to_string()).collect();
    models_mgr
        .upsert(
            "ep-default",
            "默认",
            "http://127.0.0.1:1",
            None,
            &owned,
            true,
        )
        .expect("写入默认端点");
    models_mgr
}

fn task_with_model(store: &crate::state::Store, model: Option<&str>) -> crate::state::TaskRow {
    let scope = store
        .create_scope(crate::state::ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "严格解析编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 2,
            concurrency: 1,
            budget: &serde_json::json!({}),
            source: "manual",
            notify_session: None,
        })
        .expect("建 scope");
    store
        .create_task(TaskInput {
            scope_id: &scope.id,
            title: "严格解析任务",
            description: None,
            model,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .expect("建任务")
}

#[test]
fn resolve_for_unknown_explicit_model_is_rejected_without_fallback() {
    let (_dir, store) = temp_store();
    let _models = seed_default_endpoint(&store, &["fallback-model"]);
    let t = task_with_model(&store, Some("ghost-model"));
    let w = LlmWorker::new(test_runtime(&store));
    let err = w.resolve_for(&t).expect_err("显式指定不存在的模型必须报错");
    assert!(err.to_string().contains("ghost-model"), "{err}");
}

#[test]
fn resolve_default_prefers_configured_default_model() {
    let (_dir, store) = temp_store();
    let models = seed_default_endpoint(&store, &["first-model", "second-model"]);
    let w = LlmWorker::new(test_runtime(&store));
    let (_, model) = w
        .resolve_default()
        .expect("未配置 default_model 时取默认端点首模型");
    assert_eq!(model, "first-model");

    models.set_default_model(Some("second-model")).unwrap();
    let (_, model) = w.resolve_default().expect("显式 default_model 可用");
    assert_eq!(model, "second-model");

    models.set_default_model(Some("retired-model")).unwrap();
    let err = w
        .resolve_default()
        .expect_err("default_model 不可用时不得静默回落到端点首模型");
    assert!(err.to_string().contains("retired-model"), "{err}");
}

#[test]
fn retired_model_error_carries_replacements() {
    let (_dir, store) = temp_store();
    let models = seed_default_endpoint(&store, &["old-model", "new-model"]);
    let overrides = vec![crate::config::ModelOverrideConfig {
        name: "old-model".to_string(),
        retired: true,
        replaced_by: vec!["new-model".to_string()],
        ..Default::default()
    }];
    models
        .reconcile(
            "ep-default",
            Some(&[crate::provider::ModelDescriptor::from_id("new-model")]),
            &overrides,
        )
        .expect("对账应成功");
    let t = task_with_model(&store, Some("old-model"));
    let w = LlmWorker::new(test_runtime(&store));
    let err = w.resolve_for(&t).expect_err("已下线模型必须报错");
    let text = err.to_string();
    assert!(text.contains("old-model"), "{text}");
    assert!(text.contains("已下线"), "{text}");
    assert!(text.contains("new-model"), "错误文案应带替代模型: {text}");
}
