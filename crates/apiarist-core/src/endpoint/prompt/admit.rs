//! 轮次准入：登记取消句柄，处理「打断即插话」与「活跃轮拒绝」。
//!
//! 取消是协作式的（轮边界感知，收尾快）：`interrupt` 置位旧轮取消后**放锁等它收尾**，
//! 旧轮收尾要写库（落部分文本、补占位结果），持锁等会死锁。

use std::sync::Arc;

use anyhow::{anyhow, Result};
use tokio::sync::watch;

use crate::endpoint::{run_active, App, RunHandle};
use crate::sync_ext::MutexExt;

/// 准入本轮并登记取消句柄。返回 true = 确实打断了一个活跃轮。
pub(super) async fn admit(
    app: &Arc<App>,
    session_id: &str,
    cancel: watch::Sender<bool>,
    interrupt: bool,
) -> Result<bool> {
    let interrupted = if interrupt {
        let had_active = {
            let runs = app.runs.lock_recover();
            let active = run_active(&runs, session_id);
            if active {
                if let Some(h) = runs.get(session_id) {
                    let _ = h.cancel.send(true);
                }
            }
            active
        };
        if !had_active {
            false
        } else {
            let deadline = tokio::time::Instant::now() + tokio::time::Duration::from_secs(10);
            let mut waited = false;
            while tokio::time::Instant::now() < deadline {
                tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;
                if !run_active(&app.runs.lock_recover(), session_id) {
                    waited = true;
                    break;
                }
            }
            anyhow::ensure!(waited, "上一轮未能在 10 秒内停止；请稍后重试或先手动停止");
            true
        }
    } else {
        let runs = app.runs.lock_recover();
        if run_active(&runs, session_id) {
            return Err(anyhow!("该会话已有正在进行的轮次；请先停止或等待完成"));
        }
        false
    };
    app.runs
        .lock_recover()
        .insert(session_id.to_string(), RunHandle { cancel });
    Ok(interrupted)
}
