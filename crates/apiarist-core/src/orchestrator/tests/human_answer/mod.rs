//! orchestrator 测试：human 决策节点的 Store 层校验与派生（台账 D7 / B5 / B7 / B8）。
//!
//! 本文件只声明子模块与共享夹具，不含用例（规范 §2）：
//! 作答侧校验见 [`answer`]，创建侧校验见 [`create`]，
//! 派生侧（超 max_tasks 回滚、投毒检环回滚、多选派生）见 [`derive`]。
//! tick 驱动的端到端见 human_flow.rs。

mod answer;
mod create;
mod derive;

use std::sync::Arc;

use serde_json::json;

use crate::state::{ScopeInput, Store};

fn human_scope(store: &Arc<Store>, max_tasks: i64) -> String {
    store
        .create_scope(ScopeInput {
            isolation: "none",
            project_id: "default",
            name: "测试编排",
            mode: "fanout",
            join_semantics: "all",
            max_tasks,
            concurrency: 3,
            budget: &json!({ "leaseMs": 3_600_000, "budgetMs": 18_000_000 }),
            source: "manual",
            notify_session: None,
        })
        .unwrap()
        .id
}

fn status_of(store: &Arc<Store>, id: &str) -> String {
    store
        .get_task(id)
        .unwrap()
        .map(|t| t.status)
        .unwrap_or_else(|| "<absent>".into())
}
