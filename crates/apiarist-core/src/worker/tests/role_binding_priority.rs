//! ADR 0033 D1 回归：任务无显式模型、挂了带模型的父会话、同时命中角色绑定时，
//! 角色绑定必须优先于父会话模型；`orch_create` 不再把父会话模型预拷进 task.model。

use super::{temp_store, test_runtime};
use crate::models::ModelManager;
use crate::settings_roles;
use crate::state::{ScopeInput, TaskInput};
use crate::worker::LlmWorker;
use serde_json::json;
use std::sync::Arc;

#[test]
fn resolve_for_role_binding_beats_parent_session_model() {
    let (_dir, store) = temp_store();
    let models = Arc::new(ModelManager::new(store.clone()));
    models
        .upsert(
            "ep-default",
            "默认",
            "http://127.0.0.1:1",
            None,
            &["default-model".to_string()],
            true,
        )
        .unwrap();
    models
        .upsert(
            "ep-sess",
            "会话端点",
            "http://127.0.0.1:3",
            None,
            &["sess-model".to_string()],
            false,
        )
        .unwrap();
    models
        .upsert(
            "ep-radiance",
            "Radiance",
            "http://127.0.0.1:2",
            None,
            &["radiance".to_string()],
            false,
        )
        .unwrap();
    let binding = json!({
        "version": 1,
        "roles": [{
            "role": "implement",
            "name_zh": "实现",
            "model": "radiance",
            "prompt": "你扮演实现角色：以最小改动完成任务。",
            "source": "imported"
        }]
    });
    settings_roles::set(&store, &binding, "tester", "client").unwrap();
    let session = store
        .create_session("父会话", None, Some("sess-model"), None, None, "main")
        .expect("建会话");
    let sc = store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "角色绑定优先编排",
            mode: "pipeline",
            join_semantics: "all",
            max_tasks: 3,
            concurrency: 1,
            budget: &json!({}),
            source: "session",
            notify_session: None,
        })
        .expect("建 scope");
    let t = store
        .create_task(TaskInput {
            scope_id: &sc.id,
            title: "角色绑定优先任务",
            description: None,
            model: None,
            role: Some("implement"),
            parent_session_id: Some(&session.id),
            kind: "llm",
            command: None,
        })
        .expect("建子任务");

    let w = LlmWorker::new(test_runtime(&store));
    let (ep, model) = w.resolve_for(&t).expect("解析应成功");
    assert_eq!(ep.id, "ep-radiance", "角色绑定应优先于父会话模型");
    assert_eq!(model, "radiance");
}
