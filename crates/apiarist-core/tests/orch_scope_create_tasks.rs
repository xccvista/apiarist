//! 编排创建面集成测试（C2）：`parse_task_specs` 解析出的声明能否原样落成 scope 的子任务。
//!
//! 这条链路是 RPC `orchestration/scope/create` 收 `tasks` 字段的内核侧实现：
//! 解析复用 `orchestrator::task_spec`（与 `orch_create` 工具同一套校验），落库走 `Store::create_task`。
//! 因此本测试同时守两件事：kind/command 的落库形态、以及 `max_tasks` 上限由 store 把关。

use apiarist_core::orchestrator::task_spec::parse_task_specs;
use apiarist_core::state::{ScopeInput, Store, TaskInput};
use serde_json::json;

/// 开一个临时库；返回 (store, 临时目录) 供测试结束清理。
fn temp_store() -> (Store, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("apiarist-orch-tasks-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).expect("创建临时目录");
    let store = Store::open(&dir.join("apiarist.db")).expect("打开状态库");
    store.ensure_default_project().expect("建默认项目");
    (store, dir)
}

/// 建 scope 的公共入参（只有 name / max_tasks 可变）。
static EMPTY_BUDGET: std::sync::OnceLock<serde_json::Value> = std::sync::OnceLock::new();

fn empty_budget() -> &'static serde_json::Value {
    EMPTY_BUDGET.get_or_init(|| json!({}))
}

fn scope_input<'a>(name: &'a str, max_tasks: i64) -> ScopeInput<'a> {
    ScopeInput {
        isolation: "none",
        project_id: "default",
        name,
        mode: "fanout",
        join_semantics: "all",
        max_tasks,
        concurrency: 2,
        budget: empty_budget(),
        source: "manual",
        notify_session: None,
    }
}

#[test]
fn parsed_specs_land_as_scope_tasks() {
    let (store, dir) = temp_store();
    let scope = store
        .create_scope(scope_input("RPC 建编排", 3))
        .expect("建 scope");

    let args = json!({
        "tasks": [
            "标题一",
            { "title": "下载", "kind": "command", "command": "curl -fsSL -o a https://x" }
        ]
    });
    let specs = parse_task_specs(&args).expect("解析 tasks");
    assert_eq!(specs.len(), 2);

    for spec in &specs {
        store
            .create_task(TaskInput {
                scope_id: &scope.id,
                title: &spec.title,
                description: None,
                model: spec.model.as_deref(),
                role: spec.role.as_deref(),
                parent_session_id: None,
                kind: spec.kind,
                command: spec.command.as_deref(),
            })
            .expect("建子任务");
    }

    let tasks = store
        .list_tasks("default", Some(&scope.id))
        .expect("列子任务");
    assert_eq!(tasks.len(), 2, "两条声明都应落库");
    assert_eq!(tasks[0].kind, "llm");
    assert!(tasks[0].command.is_none(), "llm 子任务不得带 command");
    assert_eq!(tasks[1].kind, "command");
    assert!(
        tasks[1]
            .command
            .as_deref()
            .is_some_and(|c| c.starts_with("curl")),
        "command 子任务应带命令文本：{:?}",
        tasks[1].command
    );
    assert!(
        tasks.iter().all(|t| t.status == "pending"),
        "新建子任务一律 pending，等调度器领取"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn max_tasks_ceiling_is_enforced_by_store() {
    let (store, dir) = temp_store();
    let scope = store
        .create_scope(scope_input("上限编排", 1))
        .expect("建 scope");

    store
        .create_task(TaskInput {
            scope_id: &scope.id,
            title: "第一条",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .expect("第一条应成功");
    let err = store
        .create_task(TaskInput {
            scope_id: &scope.id,
            title: "第二条",
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: "llm",
            command: None,
        })
        .expect_err("超过 max_tasks 应被拒");
    assert!(
        err.to_string().contains("任务数已达上限"),
        "错误文案应说明上限，实际：{err}"
    );
    assert_eq!(
        store
            .list_tasks("default", Some(&scope.id))
            .expect("列子任务")
            .len(),
        1,
        "被拒的第二条不得落库"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn malformed_specs_are_rejected_before_any_write() {
    let (store, dir) = temp_store();
    // 解析失败发生在建 scope 之前（RPC 分支同序），因此不产生任何写入。
    let bad = json!({ "tasks": [{ "title": "t", "kind": "nope" }] });
    assert!(parse_task_specs(&bad).is_err(), "非法 kind 应在解析期被拒");

    let scope = store
        .create_scope(scope_input("无任务编排", 3))
        .expect("建 scope");
    assert!(
        store
            .list_tasks("default", Some(&scope.id))
            .expect("列子任务")
            .is_empty(),
        "不带 tasks 的旧调用形态：scope 建出来但没有子任务"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// D3 收口（台账）：批量创建面在任务落库后走 `add_task_deps` 把下标边翻译成
/// `task_deps` 行。检环/mode 生边的语义由 `orchestrator::dag` 纯函数自测覆盖，
/// 本测试守「翻译与落库形态」：pipeline 3 任务 → 2 条边（下游, 上游）。
#[test]
fn dag_edges_land_in_task_deps() {
    let (store, dir) = temp_store();
    let scope = store
        .create_scope(scope_input("链式编排", 3))
        .expect("建 scope");

    let mut ids = Vec::new();
    for title in ["调研", "开发", "审查"] {
        ids.push(
            store
                .create_task(TaskInput {
                    scope_id: &scope.id,
                    title,
                    description: None,
                    model: None,
                    role: None,
                    parent_session_id: None,
                    kind: "llm",
                    command: None,
                })
                .expect("建子任务")
                .id,
        );
    }

    let edges =
        apiarist_core::orchestrator::dag::build_edges("pipeline", 3, &[]).expect("pipeline 生边");
    store
        .add_task_deps(&scope.id, &ids, &edges)
        .expect("依赖边落库");

    let deps = store.list_task_deps(&scope.id).expect("读依赖边");
    assert_eq!(
        deps,
        vec![
            (ids[1].clone(), ids[0].clone()),
            (ids[2].clone(), ids[1].clone()),
        ],
        "pipeline 应落成线性链 0→1→2 的两条边"
    );

    // 成环的边在建 scope 之前就被 dag::ensure_acyclic 拒掉（零写入）；
    // 这里补一条 Store 侧的防御：下标越界必须报错而不是静默丢边。
    let err = store
        .add_task_deps(&scope.id, &ids, &[(0, 9)])
        .expect_err("越界下标应被拒");
    assert!(
        err.to_string().contains("越界"),
        "错误文案应说明越界：{err}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn task_create_rpc_kind_and_command_are_accepted() {
    let (store, dir) = temp_store();
    let scope = store
        .create_scope(scope_input("RPC kind command", 3))
        .expect("建 scope");

    let command_specs = parse_task_specs(&json!({
        "tasks": [{ "title": "跑命令", "kind": "command", "command": "ls" }]
    }))
    .expect("解析 command 任务");
    assert_eq!(command_specs.len(), 1);
    let command_task = store
        .create_task(TaskInput {
            scope_id: &scope.id,
            title: &command_specs[0].title,
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: command_specs[0].kind,
            command: command_specs[0].command.as_deref(),
        })
        .expect("建 command 任务");
    assert_eq!(command_task.kind, "command");

    let default_specs = parse_task_specs(&json!({
        "tasks": [{ "title": "默认任务" }]
    }))
    .expect("解析默认任务");
    assert_eq!(default_specs[0].kind, "llm");
    assert!(default_specs[0].command.is_none());
    let default_task = store
        .create_task(TaskInput {
            scope_id: &scope.id,
            title: &default_specs[0].title,
            description: None,
            model: None,
            role: None,
            parent_session_id: None,
            kind: default_specs[0].kind,
            command: default_specs[0].command.as_deref(),
        })
        .expect("建默认任务");
    assert_eq!(default_task.kind, "llm");
    assert!(default_task.command.is_none());

    let bad = json!({ "tasks": [{ "title": "t", "kind": "llm", "command": "ls" }] });
    assert!(
        parse_task_specs(&bad).is_err(),
        "kind=llm 带 command 应被拒"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// T-HUMAN-MODEL 回归：kind=human 的 tasks[].model 必须原样落库。
#[test]
#[rustfmt::skip]
fn human_task_keeps_explicit_model() {
    let (store, dir) = temp_store();
    let scope = store.create_scope(scope_input("human model 透传", 3)).expect("建 scope");
    let specs = parse_task_specs(&json!({
        "tasks": [{"title": "确认", "kind": "human", "model": "qwen-test",
            "ask": {"question": "继续?", "options": ["继续"],
                "branches": {"继续": [{"title": "下一步"}]}}}]
    }))
    .expect("解析 human 任务");
    let ask = specs[0].ask.as_ref().expect("human 必带 ask");
    let task = store
        .create_human_task_with_model(&scope.id, &specs[0].title, specs[0].model.as_deref(), None, ask)
        .expect("建 human 决策节点");
    assert_eq!(task.model.as_deref(), Some("qwen-test"), "tasks[].model 应原样落库");
    assert_eq!(task.kind, "human");
    let _ = std::fs::remove_dir_all(&dir);
}
