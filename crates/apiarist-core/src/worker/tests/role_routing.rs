//! D5 角色路由验收（台账 D5）：resolve_for 解析链
//! （任务模型 > 角色绑定 > 父会话模型 > 默认端点）、未知模型名回落、
//! 角色 prompt 进 worker 首条消息、无模型配置时 RoutingWorker 的可用性边界。

#[cfg(unix)]
use super::{cmd_task, temp_store, test_runtime};
use super::{scope, task};
use crate::models::ModelManager;
use crate::permission::Broker;
use crate::settings_roles;
use crate::state::{ScopeInput, Store, TaskInput, TaskRow};
use crate::worker::{
    build_exec_messages, ExecContext, ExecCtx, LlmWorker, RoutingWorker, WorkerBackend,
};
use serde_json::json;
use std::sync::Arc;

/// implement 角色绑定：模型由参数给定，prompt 固定（验收断言用）。
fn binding(model: &str) -> serde_json::Value {
    json!({
        "version": 1,
        "roles": [{
            "role": "implement",
            "name_zh": "实现",
            "model": model,
            "prompt": "你扮演实现角色：以最小改动完成任务。",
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

fn make_scope(store: &Store, source: &str) -> crate::state::ScopeRow {
    store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "角色路由编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks: 3,
            concurrency: 1,
            budget: &json!({}),
            source,
            notify_session: None,
        })
        .expect("建 scope")
}

fn make_task(
    store: &Store,
    scope_id: &str,
    title: &str,
    model: Option<&str>,
    role: Option<&str>,
) -> TaskRow {
    store
        .create_task(TaskInput {
            scope_id,
            title,
            description: None,
            model,
            role,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .expect("建子任务")
}

/// 验收①：绑定 implement→radiance 后建 role="implement" 任务，
/// resolve_for 命中绑定模型；任务自带模型仍优先于角色绑定。
#[cfg(unix)]
#[test]
fn resolve_for_role_binding_hits_bound_model() {
    let (store, dir) = temp_store();
    let models = Arc::new(ModelManager::new(store.clone()));
    // 默认端点挂别的模型、绑定模型挂非默认端点：命中绑定才证明链走了角色档。
    models
        .upsert(
            "ep-default",
            "默认",
            "http://127.0.0.1:1",
            None,
            &["other-model".to_string()],
            true,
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
    settings_roles::set(&store, &binding("radiance"), "tester", "client").unwrap();
    let sc = make_scope(&store, "manual");

    let t = make_task(&store, &sc.id, "实现角色任务", None, Some("implement"));
    // 透传验收：role 落库并读回。
    assert_eq!(t.role.as_deref(), Some("implement"));

    let w = make_worker(&store, models);
    let (ep, model) = w.resolve_for(&t).expect("解析应成功");
    assert_eq!(ep.id, "ep-radiance");
    assert_eq!(model, "radiance");

    // 优先级：任务指定模型 > 角色绑定。
    let explicit = make_task(
        &store,
        &sc.id,
        "指定模型任务",
        Some("other-model"),
        Some("implement"),
    );
    let (ep2, model2) = w.resolve_for(&explicit).expect("解析应成功");
    assert_eq!(ep2.id, "ep-default");
    assert_eq!(model2, "other-model");

    // 角色 prompt 能从绑定条目读出（进首条消息见下一条验收）。
    let prompt = w.role_prompt_for(&t).expect("应读到角色 prompt");
    assert!(prompt.contains("你扮演实现角色"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// 验收②：绑定未知模型名 → warn 回落默认端点，不报错。
#[cfg(unix)]
#[test]
fn resolve_for_unknown_role_model_falls_back_to_default() {
    let (store, dir) = temp_store();
    let models = Arc::new(ModelManager::new(store.clone()));
    models
        .upsert(
            "ep-default",
            "默认",
            "http://127.0.0.1:1",
            None,
            &["fallback-model".to_string()],
            true,
        )
        .unwrap();
    settings_roles::set(&store, &binding("no-such-model"), "tester", "client").unwrap();
    let sc = make_scope(&store, "manual");
    let t = make_task(&store, &sc.id, "未知模型角色任务", None, Some("implement"));

    let w = make_worker(&store, models);
    let (ep, model) = w.resolve_for(&t).expect("未知模型名应回落而非报错");
    assert_eq!(ep.id, "ep-default");
    assert_eq!(model, "fallback-model");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 链第三档：无任务模型、无角色，只挂父会话 → 命中会话模型。
#[cfg(unix)]
#[test]
fn resolve_for_falls_back_to_parent_session_model() {
    let (store, dir) = temp_store();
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
    let session = store
        .create_session("父会话", None, Some("sess-model"), None, None, "main")
        .expect("建会话");
    // 挂父会话要求编排 source=session（C4 配对约束）。
    let sc = make_scope(&store, "session");
    let t = store
        .create_task(TaskInput {
            scope_id: &sc.id,
            title: "会话模型任务",
            description: None,
            model: None,
            role: None,
            parent_session_id: Some(&session.id),
            kind: "llm",
            command: None,
        })
        .expect("建子任务");

    let w = make_worker(&store, models);
    let (ep, model) = w.resolve_for(&t).expect("解析应成功");
    assert_eq!(ep.id, "ep-sess");
    assert_eq!(model, "sess-model");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 验收③：角色 prompt 出现在 worker 首条消息（系统消息）；未绑定角色不出现。
#[test]
fn role_prompt_appears_in_first_message() {
    let ctx = ExecContext {
        project_root: None,
        work_dir: None,
        upstream: "",
        ledger: "",
    };
    let msgs = build_exec_messages(
        &task(),
        &scope(),
        Some("你扮演实现角色：以最小改动完成任务。"),
        &ctx,
    );
    assert!(msgs[0].content.contains("角色要求"));
    assert!(msgs[0].content.contains("你扮演实现角色"));
    assert!(msgs[0].content.contains("apiarist 的编排 worker"));

    let plain = build_exec_messages(&task(), &scope(), None, &ctx);
    assert!(!plain[0].content.contains("角色要求"));
    assert!(plain[0].content.contains("apiarist 的编排 worker"));
}

/// 未配置默认端点时 RoutingWorker 的可用性边界：llm 子任务不可派发，
/// command 子任务不受模型配置影响。
#[cfg(unix)]
#[tokio::test]
async fn routing_worker_runs_command_without_model_config() {
    let (store, dir) = temp_store();
    let worker = RoutingWorker::new(test_runtime(&store));
    // 未配置默认端点：llm 子任务不可派发，command 子任务不受影响。
    assert!(!worker.available());
    assert!(!worker.can_execute(&task()));
    assert!(worker.can_execute(&cmd_task("echo hi")));
    let out = worker
        .execute(
            &cmd_task("echo routed-ok"),
            &scope(),
            ExecCtx {
                worker_session: None,
                upstream: "",
                work_dir: None,
            },
        )
        .await
        .expect("command 子任务应执行");
    assert_eq!(out.result.kind, "command");
    assert_eq!(out.result.status, "succeeded");
    assert_eq!(out.result.artifacts[0]["stdout_head"], "routed-ok");
    let _ = std::fs::remove_dir_all(&dir);
}
