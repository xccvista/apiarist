//! 提示执行：主会话侧的适配层。
//!
//! v26：`session/prompt` 支持可选 `interrupt: true`——会话有活跃轮时先取消它
//! （等收尾，至多 10s）再执行本轮，即「打断即插话」；不带该参数时行为不变
//! （活跃轮期间拒绝新消息）。
//!
//! # 这里只剩主会话特有的事
//!
//! 执行循环（重建上下文 → 流式调用 → 收集 → 落库 → 工具批 → 判停）在
//! [`crate::agent::run_turn`]，主会话与编排 worker 共用同一份。本文件负责把它
//! **特有的输入解析出来、把结论翻译回 RPC JSON**：
//!
//! - 准入 / 插话、斜杠命令、意图注入、`status == "ended"` 守卫；
//! - 端点与模型的绑定（含遗留会话懒绑定）、会话覆盖、能力档位探测；
//! - **会话自动改名**：`message_count == 0` 时按首条用户消息命名。
//!   这条绝不能下沉——worker 会话的 `"worker: "` 前缀会在第一轮就被冲掉。

use crate::logging::LogErr;

use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::mpsc;

use crate::agent::policy::{TurnPolicy, TurnRequest, TurnSampling};
use crate::agent::run_turn;
use crate::context;
use crate::endpoint::context_guard::effective_threshold;
use crate::state::SessionRow;

use intent::compose_turn_system;

use super::*;

mod admit;
mod commands;

pub(crate) async fn run_prompt(
    app: &Arc<App>,
    params: &Value,
    out_tx: &mpsc::Sender<String>,
) -> Result<Value> {
    let session_id = params
        .get("sessionId")
        .and_then(|s| s.as_str())
        .ok_or_else(|| anyhow!("缺少 sessionId"))?
        .to_string();
    let text = params
        .get("text")
        .and_then(|s| s.as_str())
        .ok_or_else(|| anyhow!("缺少 text"))?
        .to_string();

    let sess: SessionRow = app
        .store
        .get_session(&session_id)?
        .ok_or_else(|| anyhow!("会话不存在: {session_id}"))?;
    // 归档会话不可变（FR-SESS-28）：先恢复再发送，历史与目录原样保留。
    anyhow::ensure!(
        sess.status != "ended",
        "会话已结束；请先恢复（session/reopen）再发送新消息"
    );

    let binding_revision = crate::knowledge::delivery::revision(&app.store, &session_id)?;
    // 登记取消句柄并准入本轮（打断即插话 / 活跃轮拒绝，见 admit.rs）。
    let (cancel_tx, mut cancel_rx) = tokio::sync::watch::channel(false);
    let interrupted = admit::admit(
        app,
        &session_id,
        cancel_tx,
        params
            .get("interrupt")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
    )
    .await?;
    // 插话语义可见：历史里留一条系统注记，用户能看见「上一轮被打断」。
    if interrupted {
        record_system_note(
            &app.store,
            &session_id,
            "[系统] 上一轮已被打断（用户插话）。",
        );
    }

    // 斜杠命令：内置命令 / 未装配命令交给 run_command；命令贡献点（Skill / 插件）
    // 作为本轮 system 指令注入，用户消息仍记录原始调用，不执行插件代码。
    let system_extra =
        match commands::handle(app, &sess, &session_id, &text, out_tx, &mut cancel_rx).await? {
            commands::SlashOutcome::Early(v) => return Ok(v),
            commands::SlashOutcome::Extra(e) => e,
        };

    // 未绑定会话（早期无端点时创建的遗留会话）：存在默认端点则自动绑定并使用它，
    // 避免配置补齐后旧会话仍报「未绑定模型端点」。
    let (endpoint_id, model) = match sess.provider_ref.clone() {
        Some(ep) => (
            ep,
            sess.model.clone().unwrap_or_else(|| "default".to_string()),
        ),
        None => {
            let (ep, model, _) = pick_model_cached(app);
            let ep = ep.ok_or_else(|| {
                anyhow!("该会话未绑定模型端点；请先执行 apiarist model add，再 apiarist model use")
            })?;
            let model = model.unwrap_or_else(|| "default".to_string());
            app.store.set_session_model(&session_id, &ep, &model)?;
            (ep, model)
        }
    };
    let endpoint = app.models.get(&endpoint_id)?;
    let api_key = app.models.api_key(&endpoint)?;
    // 首次对话探测工具契约与视觉能力（共用一次 `/props`，结果缓存）。
    let caps = app
        .runtime
        .caps(&endpoint_id, &model, &endpoint.base_url, api_key.as_deref())
        .await;
    let ov = SessionOverride::load(&app.store, &session_id);

    // 会话工作目录（遗留会话懒分配）
    let sess = ensure_working_dir(app, &sess)?;
    let working_dir = PathBuf::from(sess.working_dir.clone().unwrap_or_default());

    // 轮前闸门：占用达该端点模型窗口的阈值百分比就先自动压缩（须在用户消息落库前——压缩会整段替换历史）
    context_guard::guard_turn(
        &app.runtime,
        &sess,
        &text,
        &endpoint,
        api_key.as_deref(),
        effective_threshold(app),
        &mut cancel_rx,
    )
    .await?;

    // 用户消息先落库（调用失败也不丢）
    let message_id = app.store.add_message(&session_id, "user", &text, None)?;
    crate::knowledge::tree::intake::on_message(&app.store, &session_id, message_id)
        .ignore_with_log("知识候选未生成，可手动选取原话");
    if sess.message_count == 0 {
        app.store
            .rename_session(&session_id, &context::derive_session_name(&text))
            .ignore_with_log("会话自动改名");
    }

    // system 组装（编排摘要 → 行业包摘要 → 意图机制段 →（obscura 在场时）浏览器
    // 引擎工具摘要 → 命令贡献点恒在末位，布局不变量见 intent::compose_turn_system）。
    // 都不改写落库的用户消息，且意图结论只落盘与投影、不进 system（ADR 0018 D3）。
    let system_prompt =
        compose_turn_system(app, &sess, &text, system_extra, out_tx, &mut cancel_rx).await;

    // 主会话策略：完整审批、无禁用集、无编排审计上下文。差异全部收进 `TurnPolicy`
    // （见 `crate::agent::policy`），执行循环里不出现「这是主会话还是 worker」的分支。
    let policy = TurnPolicy {
        audit_only: false,
        deny_tools: &[],
        out_tx,
        orch_task_id: None,
        orch_scope_id: None,
        max_rounds: MAX_TOOL_ROUNDS,
        tools_enabled: true,
    };
    let sampling = TurnSampling {
        temperature: ov.temperature,
        max_tokens: app.config.max_tokens,
        reasoning_effort: ov.reasoning_effort.clone(),
        max_context_messages: app.config.max_context_messages,
        compact_threshold_pct: effective_threshold(app),
    };
    let req = TurnRequest {
        binding_revision: binding_revision.map(|revision| {
            crate::knowledge::delivery::BindingAtTurn {
                revision,
                message_id,
            }
        }),
        session_id: &session_id,
        session: &sess,
        endpoint: &endpoint,
        api_key: api_key.as_deref(),
        model: &model,
        system_prompt: &system_prompt,
        caps,
        sampling,
        policy,
    };
    let out = run_turn(&app.runtime, req, &mut cancel_rx).await?;

    Ok(json!({
        "stopReason": out.stop_reason,
        "usage": out.usage,
        "chars": out.chars,
        "reasoningChars": out.reasoning_chars,
        "toolRounds": out.rounds,
        "workingDir": working_dir.to_string_lossy(),
    }))
}
