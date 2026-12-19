//! CLI 命令：外部 Agent 服务（`apiarist agent tools|call`）。

use anyhow::Result;
use apiarist_core::agent_service::{enabled_tool_specs, load_config, AgentService};
use serde_json::{json, Value};
use std::io::Read;

use crate::args::*;

pub(crate) async fn agent_cmd(cmd: AgentCmd) -> Result<()> {
    match cmd {
        AgentCmd::Tools { config } => {
            let cfg = match load_config(config.as_deref()) {
                Ok(c) => c,
                Err(e) => fail_config(&e.to_string()),
            };
            let tools: Vec<Value> = enabled_tool_specs(&cfg)
                .into_iter()
                .map(|t| {
                    json!({
                        "name": t.name,
                        "title": t.title,
                        "description": t.description,
                        "inputSchema": t.schema,
                    })
                })
                .collect();
            println!("{}", json!({ "ok": true, "result": { "tools": tools } }));
            Ok(())
        }
        AgentCmd::Call {
            tool,
            json: raw,
            config,
        } => {
            let text = if raw == "-" {
                let mut buf = String::new();
                std::io::stdin().read_to_string(&mut buf)?;
                buf
            } else {
                raw
            };
            let args: Value = match serde_json::from_str::<Value>(&text) {
                Ok(v) if v.is_object() => v,
                Ok(_) => fail_invalid("--json 必须是 JSON 对象"),
                Err(e) => fail_invalid(&format!("--json 解析失败: {e}")),
            };
            let cfg = match load_config(config.as_deref()) {
                Ok(c) => c,
                Err(e) => fail_config(&e.to_string()),
            };
            let mut service = match AgentService::connect(cfg).await {
                Ok(s) => s,
                Err(e) => {
                    println!("{}", e.error_envelope());
                    std::process::exit(2);
                }
            };
            let envelope = service.call_tool_json(&tool, args).await;
            println!("{envelope}");
            if envelope.get("ok").and_then(Value::as_bool) == Some(true) {
                Ok(())
            } else {
                std::process::exit(2);
            }
        }
    }
}

fn fail_config(message: &str) -> ! {
    println!(
        "{}",
        json!({
            "ok": false,
            "error": { "code": "CONFIG_ERROR", "message": message, "retryable": false }
        })
    );
    std::process::exit(2);
}

fn fail_invalid(message: &str) -> ! {
    println!(
        "{}",
        json!({
            "ok": false,
            "error": { "code": "INVALID_ARGUMENT", "message": message, "retryable": false }
        })
    );
    std::process::exit(2);
}
