//! server 生命周期：启动连接、运行时启用 / 停用、reload、停机回收、失败降级。
//!
//! 约定：单个 server 失败只降级（`mark_unavailable`），绝不阻断内核启动。

use crate::logging::LogErr;

use super::McpRegistry;
use crate::mcp::transport;
use crate::sync_ext::RwLockExt;
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::sync::atomic::Ordering;

impl McpRegistry {
    /// 在开放端口**之前**调用；单个 server 失败只告警，不阻断内核启动。
    pub async fn connect_all(&self) {
        for idx in 0..self.slots.len() {
            if !self.slots[idx].enabled.load(Ordering::Relaxed) {
                continue;
            }
            if let Err(e) = self.connect_one(idx, false).await {
                log::warn!(
                    "MCP server {} 连接失败（不影响内核启动）：{e}",
                    self.slots[idx].cfg.name
                );
                self.mark_unavailable(idx, e.to_string()).await;
            }
        }
        self.log_tool_budget();
    }

    /// `_apiarist/mcp/reload`：重连 + 重新 `tools/list` + 重算 pin；定义变化即撤授权。
    pub async fn reload(&self, name: Option<&str>) -> Value {
        let mut done = Vec::new();
        for idx in 0..self.slots.len() {
            let n = &self.slots[idx].cfg.name;
            if name.is_some_and(|want| want != n) {
                continue;
            }
            match self.connect_one(idx, true).await {
                Ok(()) => done.push(json!({ "name": n, "ok": true, "status": self.status_of(n) })),
                Err(e) => {
                    self.mark_unavailable(idx, e.to_string()).await;
                    done.push(json!({ "name": n, "ok": false, "error": e.to_string() }));
                }
            }
        }
        self.log_tool_budget();
        json!({ "reloaded": done, "list": self.status_json() })
    }

    /// 运行时启用 / 停用（不写回 apiarist.toml）。
    pub async fn enable(&self, name: &str, enabled: bool) -> Result<Value> {
        let idx = self
            .slots
            .iter()
            .position(|s| s.cfg.name == name)
            .ok_or_else(|| anyhow!("MCP server 不存在: {name}"))?;
        self.slots[idx].enabled.store(enabled, Ordering::Relaxed);
        if !enabled {
            let mut guard = self.slots[idx].client.lock().await;
            if let Some(mut c) = guard.take() {
                c.close_with_timeout(transport::SHUTDOWN_TIMEOUT)
                    .await
                    .ignore_with_log("MCP 子进程收尾");
            }
            drop(guard);
            let mut s = self.state.write_recover();
            s.by_server.remove(name);
            s.pins.remove(name);
            if let Some(store) = &self.store {
                store.mcp_pin_remove(name).ignore_with_log("MCP pin 落库");
            }
            self.broker.revoke_mcp(name);
            s.statuses[idx].status = "disabled".into();
            s.statuses[idx].enabled = false;
            s.statuses[idx].tool_count = 0;
            self.rebuild_locked(&mut s);
            // C1：内容变更推进代际（与 discovery 同款）。
            drop(s);
            use crate::sync_ext::MutexExt;
            self.leases.lock_recover().advance();
        } else {
            if let Err(e) = self.connect_one(idx, true).await {
                self.mark_unavailable(idx, e.to_string()).await;
                return Err(e);
            }
        }
        Ok(self.status_json())
    }

    /// 停机：关 stdin → 限时等待 → SDK 内部 kill（见 child_process::graceful_shutdown）。
    pub async fn shutdown(&self) {
        for slot in &self.slots {
            let mut guard = slot.client.lock().await;
            if let Some(mut c) = guard.take() {
                match c.close_with_timeout(transport::SHUTDOWN_TIMEOUT).await {
                    Ok(Some(_)) => log::warn!("MCP server {} 子进程已回收", slot.cfg.name),
                    Ok(None) => {
                        log::info!("MCP server {} 清理超时，进程可能仍在退出中", slot.cfg.name)
                    }
                    Err(e) => log::warn!("MCP server {} 清理失败：{e}", slot.cfg.name),
                }
            }
        }
    }

    /// 降级：断开连接、清掉该 server 的索引与 pin、撤销授权，状态置 unavailable。
    async fn mark_unavailable(&self, idx: usize, note: String) {
        let name = self.slots[idx].cfg.name.clone();
        let mut guard = self.slots[idx].client.lock().await;
        if let Some(mut c) = guard.take() {
            c.close_with_timeout(transport::SHUTDOWN_TIMEOUT)
                .await
                .ignore_with_log("MCP 子进程收尾");
        }
        drop(guard);
        let mut s = self.state.write_recover();
        s.by_server.remove(&name);
        s.pins.remove(&name);
        if let Some(store) = &self.store {
            store.mcp_pin_remove(&name).ignore_with_log("MCP pin 落库");
        }
        self.broker.revoke_mcp(&name);
        s.statuses[idx].status = "unavailable".into();
        s.statuses[idx].tool_count = 0;
        s.statuses[idx].note = note;
        self.rebuild_locked(&mut s);
        // C1：内容变更推进代际（与 discovery 同款）。
        drop(s);
        use crate::sync_ext::MutexExt;
        self.leases.lock_recover().advance();
    }

    /// 某 server 当前生命周期状态（C1 状态机的读侧；供诊断与测试）。
    pub fn phase_of(&self, name: &str) -> Option<super::lease::ServerPhase> {
        self.state
            .read_recover()
            .statuses
            .iter()
            .find(|x| x.name == name)
            .and_then(|x| super::lease::ServerPhase::parse(&x.status))
    }
}
