//! 推送唤醒中继（台账 D9）：消费 `wake_outbox` 未投递行，让收件人会话真的起一轮。
//!
//! 收敛侧（`Store::converge_scope`）只落凭据；本模块是唯一投递方，四道闸：
//! ② 会话级 single-flight——收件人已有轮次在跑（`App::runs` 注册表）就本轮跳过，
//!    行保持未投递，下轮重投（合并语义：dedupe_key UNIQUE 保证不会有第二行）；
//! ③ 仅空闲才唤醒（run_prompt 入口还会在锁内复查一次，双保险）；
//! ④ `orch.autoWake` 开关（默认关）——关闭时只落 outbox 不投递；
//!    每 scope 唤醒上限 1 由收敛侧 dedupe_key 达成，这里不重复设防。
//!
//! 唤醒轮次带可见标识：会话消息前缀「编排自动唤醒」+ `scope.wake` 控制事件（控制日志）。
//! worker 会话永不是 notify_session（只有会话创建面会固化收件人），结构上不会被唤醒。
//!
//! 投递语义 = at-least-once：`run_prompt` 成功返回后才标 `delivered_at`；进程在轮次
//! 中途崩溃会让该行重启后续投（可能多起一轮，凭据不丢优先）。持续性失败（模型不可达）
//! 会按 relay 间隔重试并告警——一期 wake_outbox 无 attempts 列（DDL 归 D3），不加内存退避。

use super::{emit_domain_change, run_active, run_prompt, App};
use crate::logging::LogErr;
use crate::settings::AUTO_WAKE_KEY;
use crate::state::{ScopeRow, TaskEventInput, WakeRow};
use crate::sync_ext::MutexExt;
use anyhow::Result;
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{mpsc, watch};

/// relay 轮询间隔：与调度 tick 同频，收敛到唤醒的延迟 ≤ 1s。
const RELAY_MS: u64 = 500;
/// 单轮投递的行数上限（防一次收敛风暴占死 relay）。
const BATCH: i64 = 8;

/// 启动中继循环（幂等于「每进程调一次」；`shutdown` 置位后退场）。
pub fn spawn_relay(app: Arc<App>, mut shutdown: watch::Receiver<bool>) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_millis(RELAY_MS));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = shutdown.changed() => break,
                _ = ticker.tick() => {
                    deliver_pending(&app).await;
                }
            }
        }
    });
}

/// 投递一轮：取未投递行 → 逐行起轮。返回本次成功投递数（测试与观测用）。
pub async fn deliver_pending(app: &Arc<App>) -> usize {
    if !auto_wake_enabled(app) {
        return 0;
    }
    let rows = match app.store.pending_wake(BATCH) {
        Ok(r) => r,
        Err(e) => {
            log::warn!("wake_outbox 读取失败: {e}");
            return 0;
        }
    };
    let mut delivered = 0;
    for row in &rows {
        match deliver_one(app, row).await {
            Ok(true) => delivered += 1,
            // 忙 / 收件人已消失：不算失败，行留待下轮或已标记，静默。
            Ok(false) => {}
            Err(e) => log::warn!(
                "推送唤醒投递失败（scope={}，保持未投递待重试）: {e}",
                row.scope_id
            ),
        }
    }
    delivered
}

/// 开关判定：默认关（卡操作④）；读取失败按关处理——宁可晚醒不可误醒。
fn auto_wake_enabled(app: &App) -> bool {
    app.store
        .settings_get(AUTO_WAKE_KEY)
        .ok()
        .flatten()
        .and_then(|v| v.as_bool())
        == Some(true)
}

/// 投递单行。Ok(true) = 已起轮并标记；Ok(false) = 本轮跳过（忙 / 收件人已消失）；
/// Err = 保留未投递，下轮重试。
async fn deliver_one(app: &Arc<App>, row: &WakeRow) -> Result<bool> {
    // ② single-flight：收件人已有轮次在跑 → 合并，等它结束后由下轮 relay 重投。
    if run_active(&app.runs.lock_recover(), &row.session_id) {
        log::debug!(
            "会话 {} 忙，唤醒合并待重投（wake#{}）",
            row.session_id,
            row.id
        );
        return Ok(false);
    }
    // 收件人或编排已消失：凭据失去意义，标记退场并告警一次，不无限重试。
    if app.store.get_session(&row.session_id)?.is_none() {
        log::warn!("唤醒收件人会话已不存在（wake#{}），标记退场", row.id);
        app.store.mark_wake_delivered(row.id)?;
        return Ok(false);
    }
    let Some(scope) = app.store.get_scope(&row.scope_id)? else {
        log::warn!("唤醒目标编排已不存在（wake#{}），标记退场", row.id);
        app.store.mark_wake_delivered(row.id)?;
        return Ok(false);
    };

    let text = wake_text(app, &scope);
    let params = json!({ "sessionId": row.session_id, "text": text });
    // 唤醒轮不挂在任何 WS 连接上：流式通知进一次性通道，丢弃即静默（消息仍落库）。
    let (out_tx, out_rx) = mpsc::channel::<String>(4);
    drop(out_rx);
    match run_prompt(app, &params, &out_tx).await {
        Ok(_) => {}
        Err(e) if e.to_string().contains("已有正在进行的轮次") => {
            // 与 busy 预检之间的竞态：用户抢先起了轮。合并语义，行留下轮重投。
            log::debug!("唤醒撞上用户轮次（wake#{}），待重投", row.id);
            return Ok(false);
        }
        Err(e) => return Err(e),
    }
    // 可见标识：控制日志一条 scope.wake（dedupe 幂等，重投不重复落事件）。
    app.store
        .append_task_event(TaskEventInput {
            project_id: &scope.project_id,
            scope_id: Some(&scope.id),
            task_id: None,
            kind: "scope.wake",
            category: "control",
            message: "推送唤醒已投递：收件人会话起了一轮读取收敛结果",
            payload: Some(&json!({ "sessionId": row.session_id, "reason": row.reason })),
            dedupe_key: Some(&format!("wake-delivered-{}", row.id)),
        })
        .ignore_with_log("唤醒投递事件补记");
    emit_domain_change(app, "session/prompt", &params);
    app.store.mark_wake_delivered(row.id)?;
    Ok(true)
}

/// 唤醒消息：前缀即用户可见标识（卡操作⑤）；正文带终态明细，模型本轮就能「读到结果」。
fn wake_text(app: &App, scope: &ScopeRow) -> String {
    // 明细读失败降级为裸收敛提示：凭据已落库，模型仍可用 orch_status 查全量。
    let tasks = app
        .store
        .list_tasks(&scope.project_id, Some(&scope.id))
        .unwrap_or_default();
    let count = |want: &str| tasks.iter().filter(|t| t.status == want).count();
    let mut text = format!(
        "[编排自动唤醒]「{}」已收敛（{}）：验证通过 {} / 失败 {} / 跳过 {} / 共 {}。",
        scope.name,
        scope.status,
        count("verified"),
        count("failed"),
        count("skipped"),
        tasks.len()
    );
    let terminal: Vec<_> = tasks
        .iter()
        .filter(|t| {
            matches!(
                t.status.as_str(),
                "verified" | "failed" | "cancelled" | "skipped"
            )
        })
        .collect();
    for t in terminal.iter().take(3) {
        let title = t.title.replace(['\n', '|'], " ");
        text.push_str(&format!("\n· {}：{}", title, status_zh(&t.status)));
    }
    if terminal.len() > 3 {
        text.push_str(&format!("\n· 另有 {} 项终态未列出", terminal.len() - 3));
    }
    text.push_str("\n请查看结果并决定下一步；需要完整明细时用 orch_status 查询。");
    text
}

/// 与 orchestrator/notify.rs::status_zh 同口径（那边是拉模式通知，跨模块私有，此处镜像）。
fn status_zh(status: &str) -> &'static str {
    match status {
        "verified" => "已验证",
        "failed" => "已失败",
        "cancelled" => "已取消",
        "skipped" => "已跳过",
        _ => "其它",
    }
}
