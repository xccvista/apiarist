//! worker 测试：本文件只声明子模块与共享夹具，不含用例（规范 §2）。
//! CommandRunner 行为见 [`command_runner`]，角色路由与可用性见 [`role_routing`]。
mod command_runner;
mod complete_idle;
mod prompts;
mod role_binding_priority;
mod role_routing;
mod routing_strict;
mod verify_input;
mod verify_routing;
mod verify_verdict;

use crate::models::ModelManager;
use crate::state::{ScopeRow, Store, TaskRow};
use serde_json::json;
use std::sync::Arc;

fn task() -> TaskRow {
    TaskRow {
        id: "t1".into(),
        scope_id: "s1".into(),
        project_id: "default".into(),
        epoch: 1,
        description: None,
        title: "写一份验收报告".into(),
        model: None,
        role: None,
        kind: "llm".into(),
        command: None,
        ask: None,
        status: "verifying".into(),
        lease_until: None,
        budget_remaining_ms: None,
        watchdog: "normal".into(),
        claim: Some(json!({"text": "已生成报告"})),
        evidence: Some(json!([{"kind": "model_output", "text": "# 报告\n...hashes"}])),
        verdict: None,
        artifacts: None,
        parent_session_id: None,
        created_at: 0,
        updated_at: 0,
    }
}

fn scope() -> ScopeRow {
    ScopeRow {
        isolation: "none".to_string(),
        id: "s1".into(),
        project_id: "default".into(),
        name: "验收编排".into(),
        mode: "fanout".into(),
        join_semantics: "all".into(),
        status: "running".into(),
        max_tasks: 3,
        concurrency: 2,
        budget: json!({}),
        source: "manual".into(),
        created_at: 0,
        updated_at: 0,
        task_total: 1,
        task_terminal: 0,
        task_running: 0,
        control_mode: "auto".into(),
        notify_session: None,
    }
}

// 守卫先绑定，保证 Windows 在清理目录前先释放 SQLite 文件句柄。
fn temp_store() -> (crate::testkit::TempDir, Arc<Store>) {
    let dir = crate::testkit::temp_dir("worker-test");
    let store = Arc::new(Store::open(&dir.join("apiarist.db")).unwrap());
    store.ensure_default_project().unwrap();
    (dir, store)
}

/// 测试用执行运行时：不接 MCP（空注册表 = 工具面只有内建全集）。
fn test_runtime(store: &Arc<Store>) -> Arc<crate::agent::AgentRuntime> {
    let broker = Arc::new(crate::permission::Broker::with_store(store.clone()));
    let mcp = Arc::new(crate::mcp::McpRegistry::with_store(
        vec![],
        broker.clone(),
        Some(store.clone()),
    ));
    crate::agent::AgentRuntime::new(
        store.clone(),
        Arc::new(ModelManager::new(store.clone())),
        broker,
        mcp,
        crate::agent::ProviderOverrides::default(),
    )
}

fn cmd_task(command: &str) -> TaskRow {
    TaskRow {
        id: "ct1".into(),
        scope_id: "s1".into(),
        project_id: "default".into(),
        epoch: 1,
        description: None,
        title: "下载文件".into(),
        model: None,
        role: None,
        kind: "command".into(),
        command: Some(command.into()),
        ask: None,
        status: "running".into(),
        lease_until: None,
        budget_remaining_ms: None,
        watchdog: "normal".into(),
        claim: None,
        evidence: None,
        verdict: None,
        artifacts: None,
        parent_session_id: None,
        created_at: 0,
        updated_at: 0,
    }
}
