//! `orch_cancel` 取消围栏单测（复核修复）：worker 会话拒绝、跨项目拒绝、
//! 未绑定项目拒绝，以及同项目主会话取消的正向对照。

use super::*;
use crate::permission::Broker;
use crate::state::Store;
use crate::tools::Sandbox;
use std::sync::Arc;
use tokio::sync::mpsc;

fn temp_store() -> (Arc<Store>, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("apiarist-orch-guard-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    store.ensure_default_project().unwrap();
    (store, dir)
}

// 测试装配辅助：8 个参数分别是 ToolEnv 的独立字段（store/session/broker/out_tx/dir）
// 与三类场景开关（audit_only/orch_task_id/orch_scope_id），字段集互不重合且仅本文件调用。
#[allow(clippy::too_many_arguments)]
fn env_for<'a>(
    store: &'a Store,
    session_id: &'a str,
    broker: &'a Broker,
    out_tx: &'a mpsc::Sender<String>,
    dir: &'a std::path::Path,
    audit_only: bool,
    orch_task_id: Option<&'a str>,
    orch_scope_id: Option<&'a str>,
) -> ToolEnv<'a> {
    ToolEnv {
        session_id,
        working_dir: dir.to_path_buf(),
        sandbox: Sandbox {
            workspaces_root: dir.join("ws"),
            session_dirs: vec![],
            trash_root: dir.join("trash"),
        },
        broker,
        out_tx,
        store,
        mcp: None,
        audit_only,
        orch_task_id,
        orch_scope_id,
    }
}

fn call<'a>(env: &ToolEnv<'a>, name: &str, args: Value) -> anyhow::Result<ToolOutcome> {
    super::execute(env, name, &args).expect("编排工具名应命中分派")
}

fn expect_err(res: anyhow::Result<ToolOutcome>, msg: &str) -> String {
    match res {
        Ok(out) => panic!("{msg}（实际 Ok：{}）", out.output),
        Err(e) => e.to_string(),
    }
}

#[test]
fn worker_session_cannot_cancel_sibling_task() {
    let (store, dir) = temp_store();
    let pid = store.ensure_default_project().unwrap().id;
    let main_sid = store
        .create_session("主会话", None, None, None, Some(&pid), "main")
        .unwrap()
        .id;
    let worker_sid = store
        .create_session("worker", None, None, None, Some(&pid), "worker")
        .unwrap()
        .id;
    let broker = Broker::new();
    let (out_tx, _rx) = mpsc::channel(4);
    let main_env = env_for(&store, &main_sid, &broker, &out_tx, &dir, false, None, None);
    let worker_env = env_for(
        &store,
        &worker_sid,
        &broker,
        &out_tx,
        &dir,
        true,
        Some("t-worker"),
        Some("s-worker"),
    );

    let created = call(
        &main_env,
        "orch_create",
        json!({ "name": "围栏测试", "tasks": ["待取消"] }),
    )
    .expect("orch_create 应成功");
    assert!(created.ok, "{}", created.output);
    let scope = store.list_scopes(&pid, false).unwrap().remove(0);
    let task = store.list_tasks(&pid, Some(&scope.id)).unwrap().remove(0);

    let err = expect_err(
        call(&worker_env, "orch_cancel", json!({ "taskId": task.id })),
        "worker 取消必须被拒",
    );
    let msg = err.to_string();
    assert!(
        msg.contains("orch_cancel 在 worker 会话不可用"),
        "应说明 worker 不可用：{msg}"
    );
    assert!(msg.contains("编排者"), "应指路编排者：{msg}");
    assert_ne!(
        store.get_task(&task.id).unwrap().unwrap().status,
        "cancelled",
        "被拒后任务不得被取消"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cross_project_cancel_is_refused_for_task_and_scope() {
    let (store, dir) = temp_store();
    let pid_a = store.ensure_default_project().unwrap().id;
    let pid_b = store.create_project("另一个项目", None).unwrap().id;
    let sid_a = store
        .create_session("A 会话", None, None, None, Some(&pid_a), "main")
        .unwrap()
        .id;
    let sid_b = store
        .create_session("B 会话", None, None, None, Some(&pid_b), "main")
        .unwrap()
        .id;
    let broker = Broker::new();
    let (out_tx, _rx) = mpsc::channel(4);
    let env_a = env_for(&store, &sid_a, &broker, &out_tx, &dir, false, None, None);
    let env_b = env_for(&store, &sid_b, &broker, &out_tx, &dir, false, None, None);

    call(
        &env_a,
        "orch_create",
        json!({ "name": "A 的编排", "tasks": ["待取消"] }),
    )
    .expect("创建应成功");
    let scope = store.list_scopes(&pid_a, false).unwrap().remove(0);
    let task = store.list_tasks(&pid_a, Some(&scope.id)).unwrap().remove(0);
    let scope_status_before = store.get_scope(&scope.id).unwrap().unwrap().status;

    let by_task = expect_err(
        call(&env_b, "orch_cancel", json!({ "taskId": task.id })),
        "跨项目取消任务必须被拒",
    );
    assert!(
        by_task.to_string().contains("不能取消其它项目"),
        "{by_task}"
    );
    let by_scope = expect_err(
        call(&env_b, "orch_cancel", json!({ "scopeId": scope.id })),
        "跨项目停止编排必须被拒",
    );
    assert!(
        by_scope.to_string().contains("不能取消其它项目"),
        "{by_scope}"
    );
    assert_ne!(
        store.get_task(&task.id).unwrap().unwrap().status,
        "cancelled",
        "跨项目被拒后任务不得被取消"
    );
    assert_eq!(
        store.get_scope(&scope.id).unwrap().unwrap().status,
        scope_status_before,
        "跨项目被拒后编排状态不得变化"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn unbound_session_cancel_is_refused() {
    let (store, dir) = temp_store();
    let pid = store.ensure_default_project().unwrap().id;
    let bound_sid = store
        .create_session("已绑定", None, None, None, Some(&pid), "main")
        .unwrap()
        .id;
    let unbound_sid = store
        .create_session("未绑定", None, None, None, None, "main")
        .unwrap()
        .id;
    let broker = Broker::new();
    let (out_tx, _rx) = mpsc::channel(4);
    let bound_env = env_for(
        &store, &bound_sid, &broker, &out_tx, &dir, false, None, None,
    );
    let unbound_env = env_for(
        &store,
        &unbound_sid,
        &broker,
        &out_tx,
        &dir,
        false,
        None,
        None,
    );

    call(
        &bound_env,
        "orch_create",
        json!({ "name": "围栏测试", "tasks": ["待取消"] }),
    )
    .expect("创建应成功");
    let scope = store.list_scopes(&pid, false).unwrap().remove(0);
    let task = store.list_tasks(&pid, Some(&scope.id)).unwrap().remove(0);

    let err = expect_err(
        call(&unbound_env, "orch_cancel", json!({ "taskId": task.id })),
        "未绑定项目必须被拒",
    );
    assert!(err.to_string().contains("未绑定项目"), "{err}");
    assert_ne!(
        store.get_task(&task.id).unwrap().unwrap().status,
        "cancelled",
        "被拒后任务不得被取消"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn same_project_main_session_cancel_still_works() {
    let (store, dir) = temp_store();
    let pid = store.ensure_default_project().unwrap().id;
    let sid = store
        .create_session("主会话", None, None, None, Some(&pid), "main")
        .unwrap()
        .id;
    let broker = Broker::new();
    let (out_tx, _rx) = mpsc::channel(4);
    let env = env_for(&store, &sid, &broker, &out_tx, &dir, false, None, None);

    call(
        &env,
        "orch_create",
        json!({ "name": "正向对照", "tasks": ["待取消"] }),
    )
    .expect("创建应成功");
    let scope = store.list_scopes(&pid, false).unwrap().remove(0);
    let task = store.list_tasks(&pid, Some(&scope.id)).unwrap().remove(0);

    let out =
        call(&env, "orch_cancel", json!({ "taskId": task.id })).expect("同项目主会话取消应成功");
    assert!(out.ok, "同项目取消应成功：{}", out.output);
    assert!(out.output.contains("已取消子任务"), "{}", out.output);
    assert_eq!(
        store.get_task(&task.id).unwrap().unwrap().status,
        "cancelled"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
