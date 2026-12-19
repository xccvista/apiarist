//! 编排工具单测：`orch_create` / `orch_status` / `orch_cancel` 的落库、回显与审计。
//!
//! 工具只依赖 `ToolEnv` 的 `store` 与 `session_id`，因此其余字段（broker / sandbox / out_tx）
//! 给最小占位即可；会话必须真实落库（`orch_create` 要往里写回显、落 `parent_session_id`）。

use super::*;
use crate::permission::Broker;
use crate::state::Store;
use crate::tools::Sandbox;
use tokio::sync::mpsc;

/// 临时库 + 默认项目 + 一个绑定该项目的会话；返回 (store, session_id, project_id, 临时目录)。
fn setup() -> (std::sync::Arc<Store>, String, String, std::path::PathBuf) {
    let dir =
        std::env::temp_dir().join(format!("apiarist-orch-tool-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = std::sync::Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    let pid = store.ensure_default_project().unwrap().id;
    let session = store
        .create_session("编排测试", None, None, None, Some(&pid), "main")
        .unwrap();
    (store, session.id, pid, dir)
}

/// 构造只读编排工具所需的最小 `ToolEnv`。
fn env_for<'a>(
    store: &'a Store,
    session_id: &'a str,
    broker: &'a Broker,
    out_tx: &'a mpsc::Sender<String>,
    dir: &'a std::path::Path,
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
        audit_only: false,
        orch_task_id: None,
        orch_scope_id: None,
    }
}

/// 调编排工具；断言返回了 `Some`（命中编排分派）并取出内层 Result。
fn call<'a>(env: &ToolEnv<'a>, name: &str, args: serde_json::Value) -> anyhow::Result<ToolOutcome> {
    super::execute(env, name, &args).expect("编排工具名应命中分派")
}

#[test]
fn orch_create_lands_scope_tasks_echo_and_audit() {
    let (store, sid, pid, dir) = setup();
    let broker = Broker::new();
    let (out_tx, _rx) = mpsc::channel(1);
    let env = env_for(&store, &sid, &broker, &out_tx, &dir);

    let out = call(
        &env,
        "orch_create",
        serde_json::json!({
            "name": "导出重构",
            "tasks": ["拆分模块A", "重写模块B"],
            "mode": "fanout",
            "concurrency": 2,
        }),
    )
    .expect("orch_create 应成功");
    assert!(out.ok, "工具应成功：{}", out.output);

    // scope + 2 个子任务落库，子任务带父会话。
    let scopes = store.list_scopes(&pid, false).unwrap();
    assert_eq!(scopes.len(), 1);
    assert_eq!(scopes[0].source, "session");
    let tasks = store.list_tasks(&pid, Some(&scopes[0].id)).unwrap();
    assert_eq!(tasks.len(), 2);
    assert!(tasks
        .iter()
        .all(|t| t.parent_session_id.as_deref() == Some(sid.as_str())));

    // 会话回显：一条 kind=system 的「已创建编排」消息。
    let msgs = store.list_messages(&sid, None).unwrap();
    assert!(
        msgs.iter()
            .any(|m| m.kind == "system" && m.content.contains("已创建编排")),
        "会话应有创建回显"
    );

    // 审计：orch.tool.create 留痕。
    let filter = crate::state::AuditFilter {
        limit: 50,
        ..Default::default()
    };
    let audits = store.list_audit_events(&filter).unwrap();
    assert!(audits.iter().any(|a| a.action == "orch.tool.create"));

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn orch_create_rejects_unbound_session() {
    let dir =
        std::env::temp_dir().join(format!("apiarist-orch-tool-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = std::sync::Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    // 会话不绑定项目。
    let session = store
        .create_session("无项目", None, None, None, None, "main")
        .unwrap();
    let broker = Broker::new();
    let (out_tx, _rx) = mpsc::channel(1);
    let env = env_for(&store, &session.id, &broker, &out_tx, &dir);

    // 未绑定项目：工具以 Err 失败（框架会转成可读的 ToolOutcome::err），文案点明原因。
    let result = call(
        &env,
        "orch_create",
        serde_json::json!({ "name": "x", "tasks": ["a"] }),
    );
    let msg = match result {
        Ok(o) => panic!("未绑定项目应失败，却成功：{}", o.output),
        Err(e) => e.to_string(),
    };
    assert!(msg.contains("未绑定项目"), "错误应点明未绑定项目：{msg}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn orch_status_lists_orchestrations() {
    let (store, sid, _pid, dir) = setup();
    let broker = Broker::new();
    let (out_tx, _rx) = mpsc::channel(1);
    let env = env_for(&store, &sid, &broker, &out_tx, &dir);

    call(
        &env,
        "orch_create",
        serde_json::json!({ "name": "状态测试", "tasks": ["子任务一"] }),
    )
    .expect("创建应成功");

    let out = call(&env, "orch_status", serde_json::json!({})).expect("应返回 Some");
    assert!(out.ok);
    assert!(
        out.output.contains("状态测试"),
        "状态应列出编排：{}",
        out.output
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn orch_cancel_task_marks_cancelled() {
    let (store, sid, pid, dir) = setup();
    let broker = Broker::new();
    let (out_tx, _rx) = mpsc::channel(1);
    let env = env_for(&store, &sid, &broker, &out_tx, &dir);

    call(
        &env,
        "orch_create",
        serde_json::json!({ "name": "取消测试", "tasks": ["待取消"] }),
    )
    .expect("创建应成功");
    let scope = store.list_scopes(&pid, false).unwrap().remove(0);
    let task = store.list_tasks(&pid, Some(&scope.id)).unwrap().remove(0);

    let out = call(
        &env,
        "orch_cancel",
        serde_json::json!({ "taskId": task.id }),
    )
    .expect("应返回 Some");
    assert!(out.ok, "取消应成功：{}", out.output);
    let after = store.get_task(&task.id).unwrap().expect("任务应还在");
    assert_eq!(after.status, "cancelled");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn orch_create_keeps_explicit_model_and_leaves_default_to_resolver() {
    let dir =
        std::env::temp_dir().join(format!("apiarist-orch-tool-test-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    let store = std::sync::Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    let pid = store.ensure_default_project().unwrap().id;
    // 会话带模型：工具层不得把它预拷进 task.model，否则会抢占角色绑定模型。
    let session = store
        .create_session(
            "编排测试",
            None,
            Some("session-model"),
            None,
            Some(&pid),
            "main",
        )
        .unwrap();
    let broker = Broker::new();
    let (out_tx, _rx) = mpsc::channel(1);
    let env = env_for(&store, &session.id, &broker, &out_tx, &dir);

    let out = call(
        &env,
        "orch_create",
        serde_json::json!({
            "name": "混合任务",
            "tasks": [
                { "title": "总结日志", "role": "implement" },
                { "title": "下载文件", "kind": "command", "command": "curl -fsSL -o out.bin https://example.com/f" },
                { "title": "指定模型", "model": "gpt-x" }
            ]
        }),
    )
    .expect("orch_create 应成功");
    assert!(out.ok, "工具应成功：{}", out.output);

    let scope = store.list_scopes(&pid, false).unwrap().remove(0);
    let tasks = store.list_tasks(&pid, Some(&scope.id)).unwrap();
    assert_eq!(tasks[0].kind, "llm");
    assert_eq!(
        tasks[0].model, None,
        "未指定模型时须留空，由 resolve_for 先走角色绑定再回落父会话"
    );
    assert_eq!(
        tasks[0].role.as_deref(),
        Some("implement"),
        "role 应原样落库供解析链使用"
    );
    assert_eq!(tasks[1].kind, "command");
    assert!(tasks[1].command.as_deref().unwrap().starts_with("curl"));
    assert_eq!(
        tasks[2].model.as_deref(),
        Some("gpt-x"),
        "子任务显式自带模型应原样保留"
    );

    // 状态查询把命令子任务与命令本身亮出来。
    let st = call(
        &env,
        "orch_status",
        serde_json::json!({ "scopeId": scope.id }),
    )
    .expect("应返回 Some");
    assert!(
        st.output.contains("命令执行"),
        "状态应列出命令子任务：{}",
        st.output
    );

    // 契约校验：kind=command 缺 command / llm 带 command 都拒绝，且不留孤儿 scope。
    assert!(call(
        &env,
        "orch_create",
        serde_json::json!({ "name": "bad", "tasks": [{ "title": "t", "kind": "command" }] })
    )
    .is_err());
    assert!(call(
        &env,
        "orch_create",
        serde_json::json!({ "name": "bad", "tasks": [{ "title": "t", "command": "ls" }] })
    )
    .is_err());
    assert_eq!(
        store.list_scopes(&pid, false).unwrap().len(),
        1,
        "被拒绝的创建不应留下孤儿 scope"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn orch_tools_are_registered_in_definitions() {
    let names: Vec<String> = crate::tools::definitions()
        .iter()
        .filter_map(|t| {
            t.get("function")
                .and_then(|f| f.get("name"))
                .and_then(|n| n.as_str())
        })
        .map(str::to_string)
        .collect();
    for expected in ["orch_create", "orch_status", "orch_cancel"] {
        assert!(
            names.contains(&expected.to_string()),
            "definitions 应包含 {expected}"
        );
    }
}
