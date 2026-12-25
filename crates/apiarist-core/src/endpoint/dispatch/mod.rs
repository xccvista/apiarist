//! 方法分派：按 RPC 前缀拆到各域文件，依次尝试。

use serde_json::Value;
use std::sync::Arc;

use super::*;

mod apiarist;
mod asset;
mod audit;
mod capability;
mod chain;
mod changeset;
mod draft;
mod events;
mod inbox;
mod industry_binding;
mod industry_pack;
mod kernel;
mod knowledge_card;
mod knowledge_catalog;
mod knowledge_reader;
mod knowledge_verdict;
mod orchestration_ledger;
mod orchestration_roles;
mod orchestration_schedule;
mod orchestration_scope_edit;
mod orchestration_scope_lifecycle;
mod orchestration_status;
mod orchestration_task_execution;
mod permission;
mod project_intake;
mod project_lifecycle;
mod project_selection;
mod sandbox;
mod session_lifecycle;
mod session_settings;
mod set_config_option;
mod settings;
#[cfg(test)]
mod test_asset_delete_approval;
#[cfg(test)]
mod test_inbox_batch_guard;
#[cfg(test)]
mod test_knowledge_verdict;
#[cfg(test)]
mod test_orchestration_ledger;
#[cfg(test)]
mod test_orchestration_scope_create;
#[cfg(test)]
mod test_orchestration_verdict;
#[cfg(test)]
mod test_project_intake;
mod worktree;
mod write_intent;

/// 未命中任何域时的哨兵值（帧一定以 `{` 开头，不会冲突）。
pub(super) const UNHANDLED: &str = "\u{0}unhandled";

pub(super) async fn dispatch(app: &Arc<App>, method: &str, params: &Value, id: Value) -> String {
    let f = asset::dispatch_asset_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = audit::dispatch_audit_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = capability::dispatch_capability_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = chain::dispatch_chain_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = changeset::dispatch_changeset_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = apiarist::dispatch_apiarist_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = draft::dispatch_draft_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = events::dispatch_events_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = inbox::dispatch_inbox_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = industry_pack::dispatch_industry_pack(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = industry_binding::dispatch_industry_binding(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = kernel::dispatch_kernel_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    if let Some(reply) = knowledge_reader::dispatch_reader(&app.store, method, params, id.clone()) {
        return reply;
    }
    let f = knowledge_catalog::dispatch_knowledge_catalog(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = knowledge_card::dispatch_knowledge_card(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = knowledge_verdict::dispatch_knowledge_verdict(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f =
        orchestration_ledger::dispatch_orchestration_ledger(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = orchestration_scope_edit::dispatch_orchestration_scope_edit(
        app,
        method,
        params,
        id.clone(),
    )
    .await;
    if f != UNHANDLED {
        return f;
    }
    let f = orchestration_scope_lifecycle::dispatch_orchestration_scope_lifecycle(
        app,
        method,
        params,
        id.clone(),
    )
    .await;
    if f != UNHANDLED {
        return f;
    }
    let f = orchestration_task_execution::dispatch_orchestration_task_execution(
        app,
        method,
        params,
        id.clone(),
    )
    .await;
    if f != UNHANDLED {
        return f;
    }
    let f =
        orchestration_status::dispatch_orchestration_status(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f =
        orchestration_roles::dispatch_orchestration_roles(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f =
        orchestration_schedule::dispatch_orchestration_schedule(app, method, params, id.clone())
            .await;
    if f != UNHANDLED {
        return f;
    }
    let f = permission::dispatch_permission_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = project_intake::dispatch_project_intake(app, method, params, id.clone());
    if f != UNHANDLED {
        return f;
    }
    let f = project_lifecycle::dispatch_project_lifecycle(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = project_selection::dispatch_project_selection(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = sandbox::dispatch_sandbox_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = session_lifecycle::dispatch_session_lifecycle(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = session_settings::dispatch_session_settings(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = set_config_option::dispatch_set_config_option_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = settings::dispatch_settings_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = worktree::dispatch_worktree_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    let f = write_intent::dispatch_write_intent_1(app, method, params, id.clone()).await;
    if f != UNHANDLED {
        return f;
    }
    error_frame(id, &format!("未知方法: {method}"))
}
