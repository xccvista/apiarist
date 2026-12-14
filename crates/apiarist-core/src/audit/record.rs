//! 审计：事件落库与摘要。

use crate::state::Store;

use serde_json::{json, Value};

use super::*;

/// 落库一条审计事件。可测的严格版本；调用方用 [`record`] 做尽力而为包装。
pub fn insert(store: &Store, ev: &AuditEvent) -> anyhow::Result<()> {
    store.append_audit_event(ev)
}

/// 尽力而为写入：失败不阻断操作，只打日志。
pub fn record(store: &Store, ev: AuditEvent) {
    if let Err(e) = insert(store, &ev) {
        log::warn!("审计写入失败（action={}）：{e}", ev.action);
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut h = Sha256::new();
    h.update(bytes);
    format!("{:x}", h.finalize())
}

/// 脚本命令的脱敏摘要：只留 sha256 与长度，不含原文。
pub fn command_digest(command: &str) -> Value {
    json!({
        "command_sha256": sha256_hex(command.as_bytes()),
        "command_len": command.chars().count(),
    })
}

/// `run_script` 的审计 detail：命令摘要 + 退出码。
pub fn exec_detail(command: &str, exit_code: Option<i32>) -> Value {
    json!({
        "command_sha256": sha256_hex(command.as_bytes()),
        "command_len": command.chars().count(),
        "exit_code": exit_code,
    })
}

/// MCP 调用参数的脱敏摘要：只留 sha256。
pub fn args_hash(args: &Value) -> String {
    sha256_hex(args.to_string().as_bytes())
}
