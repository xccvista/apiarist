//! 环境变量工具：get_env（需授权）与 list_env（免授权）。

use super::auth::{audit_denied, authorize, denied, Authz};
use super::{arg_str, ToolEnv, ToolOutcome};
use crate::audit::{self, AuditEvent};
use crate::permission::Need;
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use tokio::sync::watch;

pub(super) async fn get_env(
    env: &ToolEnv<'_>,
    cancel_rx: &mut watch::Receiver<bool>,
    args: &Value,
) -> Result<ToolOutcome> {
    let name = arg_str(args, "name").ok_or_else(|| anyhow!("缺少 name"))?;
    let approval = match authorize(
        env,
        cancel_rx,
        Need::Env,
        "env",
        "读取环境变量",
        &format!("变量名：{name}"),
        "本会话允许将记住：环境变量读取（本会话后续免问）",
    )
    .await
    {
        Authz::Allowed(a) => a,
        Authz::Denied(reason) => {
            audit_denied(env, "env_read", None, json!({ "name": name }));
            return Ok(denied(reason, "读取环境变量"));
        }
        Authz::Cancelled => return Ok(ToolOutcome::cancelled()),
    };
    let value = std::env::var(name);
    // 只记变量名，绝不记录值（ADR 0016 D2）。
    let mut ev = AuditEvent::new(Some(env.session_id.to_string()), "env_read");
    ev.approval = Some(approval);
    ev.detail = Some(json!({ "name": name, "set": value.is_ok() }));
    audit::record(env.store, ev);
    Ok(match value {
        Ok(v) => ToolOutcome::ok(format!("{name}={v}")),
        Err(_) => ToolOutcome::ok(format!("{name}：（未设置）")),
    })
}

pub(super) fn list_env() -> ToolOutcome {
    let mut names: Vec<String> = std::env::vars().map(|(k, _)| k).collect();
    names.sort();
    ToolOutcome::ok(format!(
        "环境变量名（共 {} 个，值需 get_env 授权读取）：\n{}",
        names.len(),
        names.join("\n")
    ))
}
