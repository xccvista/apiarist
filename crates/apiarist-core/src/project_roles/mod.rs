//! 项目级角色目录（ADR 0038 / FR-MODEL-06 第一批）。
//!
//! 内置四角色按项目 seed 副本，可改不可删；只停用不物理删。
//! 旧全局绑定 `orch.roleBindings`（[`crate::settings_roles`]）保持原样，由后续卡迁移。

mod catalog;
mod rpc;
#[cfg(test)]
mod tests;

pub use catalog::{copy, create, disable, enable, list, update};
pub use rpc::call;

use anyhow::{bail, Result};
use serde::Serialize;

/// 项目角色目录行（JSON 字段 camelCase，与 RPC 出参一致）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectRole {
    pub id: String,
    pub project_id: String,
    pub name: String,
    pub model: String,
    pub prompt: String,
    pub enabled: bool,
    pub revision: i64,
    pub source: String,
    pub builtin_key: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

const MAX_NAME_CHARS: usize = 80;
const MAX_PROMPT_BYTES: usize = 8 * 1024;

pub(super) fn normalize_name(raw: &str) -> Result<String> {
    let name = raw.trim();
    if name.is_empty() {
        bail!("角色名称不能为空");
    }
    if name.chars().count() > MAX_NAME_CHARS {
        bail!("角色名称不能超过 {MAX_NAME_CHARS} 个字符");
    }
    Ok(name.to_string())
}

pub(super) fn normalize_model(raw: &str) -> Result<String> {
    let model = raw.trim();
    if model.chars().count() > 200 {
        bail!("角色模型标识不能超过 200 个字符");
    }
    Ok(model.to_string())
}

pub(super) fn normalize_prompt(raw: &str) -> Result<String> {
    let prompt = raw.trim();
    if prompt.is_empty() {
        bail!("角色指令不能为空");
    }
    if prompt.len() > MAX_PROMPT_BYTES {
        bail!("角色指令不能超过 8 KiB");
    }
    Ok(prompt.to_string())
}
