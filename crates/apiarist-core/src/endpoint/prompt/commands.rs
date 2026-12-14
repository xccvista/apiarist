//! 斜杠命令分流：内置命令与未装配命令交给 `run_command`；
//! 已装配的命令贡献点（Skill / 插件）作为本轮 system 指令注入，不执行插件代码。

use std::sync::Arc;

use anyhow::Result;
use serde_json::{json, Value};
use tokio::sync::{mpsc, watch};

use crate::endpoint::{is_builtin_command, run_command, App};
use crate::state::SessionRow;

use crate::endpoint::system_note::record_system_note;

/// 分流结果：`Early` = 本轮已由命令完成，直接返回响应；`Extra` = 注入的 system 指令。
pub(super) enum SlashOutcome {
    Early(Value),
    Extra(Option<String>),
}

pub(super) async fn handle(
    app: &Arc<App>,
    sess: &SessionRow,
    session_id: &str,
    text: &str,
    out_tx: &mpsc::Sender<String>,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<SlashOutcome> {
    // 斜杠命令：内置命令交给 run_command；已装配的命令贡献点（Skill / 插件）
    // 作为本轮 system 指令注入，用户消息仍记录原始调用，不执行插件代码。
    if !text.starts_with('/') {
        return Ok(SlashOutcome::Extra(None));
    }
    {
        let mut parts = text.splitn(2, char::is_whitespace);
        let cmd = parts.next().unwrap_or("").to_ascii_lowercase();
        let arg = parts.next().unwrap_or("").trim().to_string();
        if is_builtin_command(&cmd) {
            return Ok(SlashOutcome::Early(
                run_command(app, sess, text.trim().to_string(), out_tx, cancel_rx).await?,
            ));
        }
        match crate::capability::resolve_command(
            &app.store,
            sess.project_id.as_deref(),
            cmd.trim_start_matches('/'),
        )? {
            Some(resolved) => {
                let c = &resolved.contribution;
                anyhow::ensure!(
                    app.store
                        .touch_capability_activation(&c.kind, &c.capability_id)?,
                    "命令来源能力已停用：{}/{}",
                    c.kind,
                    c.capability_id
                );
                let mut ev = crate::audit::AuditEvent::new(None, "capability.command");
                ev.detail = Some(json!({
                    "kind": c.kind,
                    "id": c.capability_id,
                    "slug": format!("/{}", c.slug),
                    "sessionId": session_id,
                }));
                crate::audit::record(&app.store, ev);
                // 契约 v2：先执行命令声明的影响（写意图 / 工作流动作），再注入执行说明。
                // 声明 ≠ 授权：这里仍按会话、路径与项目逐次裁决。
                let effect = crate::capability::apply_effect(
                    &app.store,
                    session_id,
                    sess.project_id.as_deref(),
                    sess.working_dir.as_deref().map(std::path::Path::new),
                    &resolved,
                )?;
                match crate::capability::command_instruction(&resolved, &arg) {
                    Some(mut instruction) => {
                        if let Some(extra) = &effect.instruction {
                            instruction.push_str("\n\n[内核动作] ");
                            instruction.push_str(extra);
                        }
                        Ok(SlashOutcome::Extra(Some(instruction)))
                    }
                    None => {
                        let output = if effect.effect == "none" {
                            format!(
                                "命令 /{} 已装配，但来源未声明执行体（Skill 缺 SKILL.md 或插件缺 prompt），未执行。",
                                c.slug
                            )
                        } else {
                            format!(
                                "命令 /{} 已装配，但来源未声明执行体；已按 effect={} 执行内核动作：{}。",
                                c.slug, effect.effect, effect.detail
                            )
                        };
                        record_system_note(&app.store, session_id, &output);
                        Ok(SlashOutcome::Early(json!({
                            "stopReason": "command",
                            "command": format!("/{}", c.slug),
                            "output": output,
                            "chars": output.chars().count(),
                            "effect": effect.effect,
                            "effectDetail": effect.detail,
                        })))
                    }
                }
            }
            // 不是贡献点命令：保持原有「未知命令 → 帮助」的行为。
            None => Ok(SlashOutcome::Early(
                run_command(app, sess, text.trim().to_string(), out_tx, cancel_rx).await?,
            )),
        }
    }
}
