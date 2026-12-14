//! 内置斜杠命令与紧凑化。

use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::state::{MessageInput, SessionRow};

use super::*;

pub(crate) async fn run_command(
    app: &Arc<App>,
    sess: &SessionRow,
    text: String,
    _out_tx: &mpsc::Sender<String>,
    cancel_rx: &mut tokio::sync::watch::Receiver<bool>,
) -> Result<Value> {
    let session_id = sess.id.clone();
    let mut parts = text.splitn(2, char::is_whitespace);
    let cmd = parts.next().unwrap_or("").to_ascii_lowercase();
    let arg = parts.next().unwrap_or("").trim().to_string();

    // 命令的输出统一作为 assistant 消息落库（可见、可回溯），/new 除外
    let mut command = cmd.clone();
    let mut new_session_id: Option<String> = None;

    let output: String = match cmd.as_str() {
        "/help" => {
            // 内置帮助 + 当前装配到的能力命令（停用后自然消失）。
            let mut help = HELP_TEXT.to_string();
            let contributed = crate::capability::assemble(&app.store, sess.project_id.as_deref())
                .map(|a| a.commands)
                .unwrap_or_default();
            help.push_str("\n\n能力命令（来自已启用的 Skill / 插件）：");
            if contributed.is_empty() {
                help.push_str("\n（无；在能力中心启用后出现）");
            } else {
                for c in contributed {
                    help.push_str(&format!("\n/{} —— {}（{}）", c.slug, c.title, c.kind));
                }
            }
            help
        }
        "/new" => {
            let (provider_ref, model, _) = pick_model_cached(app);
            let project_id = sess.project_id.clone().unwrap_or_else(|| {
                app.store
                    .ensure_default_project()
                    .map(|p| p.id)
                    .unwrap_or_else(|_| "default".into())
            });
            let s = app.store.create_session(
                "新会话",
                provider_ref.as_deref(),
                model.as_deref(),
                None,
                Some(&project_id),
                "main",
            )?;
            // 新会话同样要有独立工作目录，不能等首次 prompt 才懒分配
            let s = assign_working_dir(app, &s, None)?;
            new_session_id = Some(s.id.clone());
            format!(
                "已创建新会话 {}（工作目录 {}）",
                s.id,
                s.working_dir.as_deref().unwrap_or("?")
            )
        }
        "/workspace" => {
            if arg.is_empty() {
                format!(
                    "本会话工作目录：{}",
                    sess.working_dir
                        .as_deref()
                        .unwrap_or("（未绑定，首次对话时自动分配）")
                )
            } else {
                let s = assign_working_dir(app, sess, Some(&arg))?;
                format!(
                    "工作目录已改绑为：{}",
                    s.working_dir.as_deref().unwrap_or("?")
                )
            }
        }
        "/fork" => {
            let upto = if arg.is_empty() {
                None
            } else {
                let n: usize = arg.parse().map_err(|_| {
                    anyhow!("/fork 需要整数编号（保留到第 N 条用户消息），如 /fork 3；不带参数分叉全部历史")
                })?;
                anyhow::ensure!(n >= 1, "编号须 ≥ 1");
                let revisions = app.store.user_message_revisions(&session_id)?;
                let Some(&rev) = revisions.get(n - 1) else {
                    anyhow::bail!("编号 {n} 超出范围（共 {} 条用户消息）", revisions.len());
                };
                Some(rev)
            };
            let report = execute_fork(app, sess, upto)?;
            format_fork_report(&report)
        }
        "/clear" => {
            let n = app.store.clear_messages(&session_id)?;
            format!("已清空本会话 {n} 条消息。")
        }
        "/compact" => run_compact(&app.runtime, sess, cancel_rx, None).await?,
        "/rewind" => {
            let points = list_rewind_points(app, sess)?;
            if arg.is_empty() {
                format_rewind_points(&points)
            } else {
                let n: usize = arg.parse().map_err(|_| {
                    anyhow!("/rewind 需要整数编号（如 /rewind 3）；不带参数列出可回滚边界")
                })?;
                let Some(point) = points.iter().find(|p| p.index == n) else {
                    anyhow::bail!(
                        "编号 {n} 超出范围（共 {} 条用户消息）；/rewind 不带参数可列出边界",
                        points.len()
                    );
                };
                let report = execute_rewind(app, sess, point.revision)?;
                format_rewind_report(&report)
            }
        }
        "/model" => {
            if arg.is_empty() {
                format!("/model 需要模型名；当前可用：{}", {
                    sess.provider_ref
                        .as_deref()
                        .and_then(|id| app.models.get(id).ok())
                        .map(|e| e.models.join(", "))
                        .unwrap_or_else(|| "（无端点）".into())
                })
            } else {
                let endpoint_id = sess
                    .provider_ref
                    .clone()
                    .ok_or_else(|| anyhow!("会话未绑定端点，无法切换模型"))?;
                // 同端点换模型：若目标不在清单内直接报错
                app.models
                    .use_for_session(&session_id, &endpoint_id, &arg)?;
                format!("模型已切换为 {arg}。")
            }
        }
        "/temperature" => {
            let v: f64 = arg.parse().map_err(|_| {
                anyhow!("/temperature 需要一个 0.0~2.0 的数字，如 /temperature 0.7")
            })?;
            anyhow::ensure!((0.0..=2.0).contains(&v), "温度须在 0.0~2.0 之间");
            let mut o = SessionOverride::load(&app.store, &session_id);
            o.temperature = Some(v);
            o.save(&app.store, &session_id).map_err(|e| anyhow!(e))?;
            format!("采样温度已设为 {v}。")
        }
        "/mcp" => {
            let names: Vec<String> = app
                .mcp
                .definitions()
                .iter()
                .filter_map(|d| d["function"]["name"].as_str().map(str::to_string))
                .collect();
            let st = app.mcp.status_json();
            let servers: Vec<String> = st["servers"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|s| {
                            let excluded = s["excluded"]
                                .as_array()
                                .map(|x| !x.is_empty())
                                .unwrap_or(false);
                            format!(
                                "- {} [{}] era={} version={} 工具 {} 个{}",
                                s["name"].as_str().unwrap_or("?"),
                                s["status"].as_str().unwrap_or("?"),
                                s["era"].as_str().unwrap_or("?"),
                                s["version"].as_str().unwrap_or(""),
                                s["toolCount"].as_u64().unwrap_or(0),
                                if excluded { "（有排除项）" } else { "" },
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            format!(
                "MCP server（{} 个）：\n{}\n\n当前可用 MCP 工具（{} 个）：\n{}",
                servers.len(),
                if servers.is_empty() {
                    "（未配置；见 apiarist.toml 的 [[mcp]]）".into()
                } else {
                    servers.join("\n")
                },
                names.len(),
                if names.is_empty() {
                    "（无）".into()
                } else {
                    names.join("\n")
                },
            )
        }
        "/effort" => {
            anyhow::ensure!(
                matches!(arg.as_str(), "off" | "low" | "medium" | "high"),
                "/effort 取值：off | low | medium | high"
            );
            let mut o = SessionOverride::load(&app.store, &session_id);
            o.reasoning_effort = Some(arg.clone());
            o.save(&app.store, &session_id).map_err(|e| anyhow!(e))?;
            format!("思考强度已设为 {arg}。")
        }
        other => {
            command = "/?".into();
            format!("未知命令 {other}。\n{HELP_TEXT}")
        }
    };

    if new_session_id.is_none() {
        // 命令输出是系统通知，不混进普通对话正文（14 §3.2）。
        app.store.add_message_typed(MessageInput {
            session_id: &session_id,
            role: "assistant",
            content: &output,
            usage: None,
            reasoning: None,
            tool_json: None,
            kind: "system",
            dedup_key: None,
        })?;
    }
    Ok(json!({
        "stopReason": "command",
        "command": command,
        "newSessionId": new_session_id,
        "output": output,
        "chars": output.chars().count(),
    }))
}

pub(crate) use compact::*;

mod compact;
#[cfg(test)]
mod tests_compact;
