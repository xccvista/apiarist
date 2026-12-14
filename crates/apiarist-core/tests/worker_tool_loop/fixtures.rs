//! worker 工具循环验收用的行夹具：一条 llm 子任务 + 一个 fanout 编排。
//!
//! 从 `main.rs` 拆出来只为守住单文件 300 行门禁；字段与拆分前逐字相同。
//! `isolation` 固定 `"none"`：本验收测的是工具面与审计，不涉及 v27 worktree 隔离。

use apiarist_core::state::{ScopeRow, TaskRow};
use serde_json::json;

pub fn task_row() -> TaskRow {
    TaskRow {
        id: "t-d2".into(),
        scope_id: "s-d2".into(),
        project_id: "default".into(),
        epoch: 1,
        title: "读文件并交付".into(),
        description: None,
        model: None,
        role: None,
        kind: "llm".into(),
        command: None,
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

pub fn scope_row() -> ScopeRow {
    ScopeRow {
        isolation: "none".to_string(),
        id: "s-d2".into(),
        project_id: "default".into(),
        name: "D2 验收编排".into(),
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
