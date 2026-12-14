//! 统一脱敏（FR-ORCH-18 / FR-GOV-14）。
//!
//! 导出与跨边界输出的 JSON 一律先过 [`json`]：
//! - 敏感字段（token / secret / password / api_key / authorization / cookie / credential）
//!   值替换为 `<redacted>`，保留字段名便于定位；
//! - `command` / `cmd` 字符串只保留 sha256 与长度（复用审计口径）；
//! - 数组与嵌套对象递归处理，其余字段原样保留。
//!
//! 本模块只处理结构化 JSON，不猜测正文语义；原始审计写入仍走 `audit` 的专用脱敏。

use crate::audit::command_digest;
use serde_json::{Map, Value};

/// 被替换后的占位符。
pub const REDACTED: &str = "<redacted>";

/// 递归脱敏一个 JSON 值。
pub fn json(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(redact_object(map)),
        Value::Array(items) => Value::Array(items.iter().map(json).collect()),
        other => other.clone(),
    }
}

fn redact_object(map: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::with_capacity(map.len());
    for (key, value) in map {
        if is_sensitive_key(key) {
            out.insert(key.clone(), Value::String(REDACTED.into()));
            continue;
        }
        if matches!(key.as_str(), "command" | "cmd") {
            if let Some(text) = value.as_str() {
                out.insert(key.clone(), command_digest(text));
                continue;
            }
        }
        out.insert(key.clone(), json(value));
    }
    out
}

/// 键名是否属于敏感字段；`max_tokens` 等复数配置不误伤。
pub fn is_sensitive_key(key: &str) -> bool {
    let k = key.to_ascii_lowercase().replace(['-', '_'], "");
    matches!(
        k.as_str(),
        "token"
            | "accesstoken"
            | "refreshtoken"
            | "idtoken"
            | "sessiontoken"
            | "secret"
            | "clientsecret"
            | "password"
            | "passwd"
            | "apikey"
            | "authorization"
            | "cookie"
            | "credential"
            | "credentials"
            | "privatekey"
    ) || k.ends_with("token")
        || k.ends_with("secret")
        || k.ends_with("password")
        || k.ends_with("apikey")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn masks_sensitive_keys_recursively() {
        let input = json!({
            "projectId": "p1",
            "token": "abc",
            "nested": { "api_key": "k", "cookie": "c", "keep": 1 },
            "list": [{ "password": "p" }, { "name": "ok" }],
            "max_tokens": 1024,
        });
        let out = json(&input);
        assert_eq!(out["token"], REDACTED);
        assert_eq!(out["nested"]["api_key"], REDACTED);
        assert_eq!(out["nested"]["cookie"], REDACTED);
        assert_eq!(out["nested"]["keep"], 1);
        assert_eq!(out["list"][0]["password"], REDACTED);
        assert_eq!(out["list"][1]["name"], "ok");
        assert_eq!(out["max_tokens"], 1024, "max_tokens 不是密钥");
    }

    #[test]
    fn command_is_digested_not_exported() {
        let out = json(&json!({ "command": "curl -H 'Authorization: Bearer x'" }));
        assert!(out["command"]["command_sha256"].as_str().unwrap().len() == 64);
        assert_eq!(out["command"]["command_len"], 33);
        assert!(!out.to_string().contains("Bearer"));
    }

    #[test]
    fn key_matching_covers_suffix_forms() {
        assert!(is_sensitive_key("access_token"));
        assert!(is_sensitive_key("ClientSecret"));
        assert!(is_sensitive_key("db-password"));
        assert!(!is_sensitive_key("token_budget"));
    }
}
