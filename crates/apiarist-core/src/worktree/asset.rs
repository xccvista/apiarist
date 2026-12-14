//! worktree：第一方 plugin 能力位注册（ADR 0019 D1、spec §7）。
//!
//! 注册口径：
//! - **幂等**：已存在就不再写，避免覆盖用户对 `enabled` 的启停选择；
//! - 首次注册后**默认启用**（`register_capability` 的库层默认是停用）；
//! - 注册失败不阻断启动，由 `server.rs` 记一条 warn。

use anyhow::Result;

use super::manifest;
use crate::state::{CapabilityInput, Store};

const KIND: &str = "plugin";

/// 确保 `plugin/worktree` 能力位已登记并启用。
pub fn ensure_worktree_capability(store: &Store) -> Result<()> {
    if store.get_capability(KIND, manifest::SLUG)?.is_some() {
        return Ok(());
    }
    register_worktree(store)?;
    store.set_capability_enabled(KIND, manifest::SLUG, true)?;
    Ok(())
}

/// 首次登记：manifest 由 [`manifest::worktree_manifest`] 提供，登记阶段即过校验。
fn register_worktree(store: &Store) -> Result<()> {
    let value = manifest::worktree_manifest();
    store.register_capability(CapabilityInput {
        kind: KIND,
        id: manifest::SLUG,
        name: "worktree 隔离",
        version: Some("1"),
        description: Some("并发 agent 任务的 git worktree 隔离与人工批准合并"),
        scope: "builtin",
        project_id: None,
        path: None,
        manifest: &value,
        triggers: &[],
        source: "builtin",
    })?;
    Ok(())
}
