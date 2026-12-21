//! assets 模块根。
//!
//! 模块级共用工具（load / record）放本文件：delete / purge / storage / register /
//! refs / text 六个兄弟文件都消费，没有单一职责的兄弟文件可归。原 helpers.rs
//! 杂物间已按 AGENTS.md §3 命名纪律拆分：回收站三件套 → delete.rs、
//! 哈希与类型推断 → register.rs。

use crate::audit::{self, AuditEvent};
use crate::logging::LogErr;
use crate::state::{AssetRow, Store};
use anyhow::{anyhow, Result};
use serde_json::Value;

mod consts;
mod delete;
mod purge;
mod refs;
mod register;
mod storage;
#[cfg(test)]
mod tests;
mod text;
mod text_io;
mod types;

pub use consts::*;
pub use delete::*;
pub use purge::*;
pub use refs::*;
pub use register::*;
pub use storage::*;
pub use text::*;
pub use text_io::*;
pub use types::*;

pub(crate) fn load(store: &Store, id: &str) -> Result<AssetRow> {
    store
        .get_asset(id)?
        .ok_or_else(|| anyhow!("资产不存在: {id}"))
}

pub(crate) fn record(store: &Store, asset: &AssetRow, action: &str, detail: Value) {
    let mut ev = AuditEvent::new(asset.session_id.clone(), action);
    ev.path = Some(asset.path.clone());
    ev.hash_before = asset.content_hash.clone();
    ev.detail = Some(detail.clone());
    audit::record(store, ev);
    store
        .append_asset_event(&asset.id, action, Some(&detail))
        .ignore_with_log("资产事件补记");
}
