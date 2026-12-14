//! grant 与库列 / JSON 的互相映射。
//!
//! `permission_requests.grant_json` 与 `permission_grants` 表用不同的表示，
//! 这里负责两边的转换。未知 `kind` 一律返回 `None` —— 宁可少授权，
//! 也不因为读到不认识的类型而放大权限。

use serde_json::Value;

use std::path::PathBuf;

use super::*;

/// 把 grant 草稿序列化为 JSON 列值；无草稿返回 None。
pub(crate) fn grant_json_str(g: &Option<Grant>) -> Option<String> {
    g.as_ref().and_then(|g| serde_json::to_string(g).ok())
}

/// Grant → 库列（采用 owned String，避免临时 `Cow` 的悬垂引用）。
pub(crate) fn grant_columns(
    g: &Grant,
) -> (&'static str, Option<String>, Option<String>, Option<String>) {
    match g {
        Grant::PathPrefix(p) => ("fs", Some(p.to_string_lossy().into_owned()), None, None),
        Grant::Exec => ("exec", None, None, None),
        Grant::Env => ("env", None, None, None),
        Grant::Mcp(server, tool) => ("mcp", None, Some(server.clone()), Some(tool.clone())),
    }
}

pub(crate) fn grant_session(row: &Value) -> String {
    row.get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

/// 库行 → Grant；未知 kind 忽略，不放大权限。
pub(crate) fn grant_from_row(row: &Value) -> Option<Grant> {
    match row.get("kind")?.as_str()? {
        "fs" => Some(Grant::PathPrefix(PathBuf::from(
            row.get("scope")?.as_str()?,
        ))),
        "exec" => Some(Grant::Exec),
        "env" => Some(Grant::Env),
        "mcp" => Some(Grant::Mcp(
            row.get("server")?.as_str()?.to_string(),
            row.get("tool")?.as_str()?.to_string(),
        )),
        _ => None,
    }
}

/// 与 `ask` 中的记忆规则保持一致：根路径不记忆、前缀去重。
pub(crate) fn apply_grant(e: &mut Grants, g: Grant) {
    match g {
        Grant::PathPrefix(p) => {
            if !is_root_like(&p) && !e.paths.iter().any(|x| covers_path(&p, x)) {
                e.paths.push(p);
            }
        }
        Grant::Exec => e.exec = true,
        Grant::Env => e.env = true,
        Grant::Mcp(server, tool) => {
            e.mcp.insert((server, tool));
        }
    }
}
