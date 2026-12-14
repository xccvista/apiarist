//! 权限：凭证持久化与重启恢复。

use crate::logging::LogErr;

use crate::audit::{self, AuditEvent};
use crate::sync_ext::MutexExt;

use crate::state::{GrantInput, Store};

use chrono::Utc;

use serde_json::{json, Value};

use std::collections::HashMap;

use std::sync::{Arc, Mutex};

use super::*;

impl Default for Broker {
    fn default() -> Self {
        Self::new()
    }
}

impl Broker {
    pub fn new() -> Self {
        Self {
            pending: Mutex::new(HashMap::new()),
            grants: Mutex::new(HashMap::new()),
            out: notify_channel(),
            store: None,
            cross_restart: false,
            turn_generation: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// 内核启动时构造：默认不续用旧授权；显式 opt-in 才从库恢复。
    pub fn with_store(store: Arc<Store>) -> Self {
        let cross_restart = store
            .settings_get("auth.persistGrants")
            .ok()
            .flatten()
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let broker = Self {
            pending: Mutex::new(HashMap::new()),
            grants: Mutex::new(HashMap::new()),
            out: notify_channel(),
            store: Some(store),
            cross_restart,
            turn_generation: std::sync::atomic::AtomicU64::new(0),
        };
        broker.restore();
        // 上次进程遗留的 pending 无法恢复 oneshot sender（等待它的轮次已随进程结束），
        // 统一标记为 timeout，避免库里永远挂着一条「待审批」事实。
        if let Some(store) = &broker.store {
            match store.expire_pending_requests() {
                Ok(ids) if !ids.is_empty() => {
                    // 会话流里的卡片同步落终态，禁止静默过期留下「等待确认」的死按钮。
                    for id in &ids {
                        PermissionRequest::resolve_card_by_request_id(id, store, CARD_TIMEOUT);
                    }
                    let mut ev = AuditEvent::new(None, "permission.request.timeout");
                    ev.detail = Some(json!({ "count": ids.len(), "reason": "kernel-restart" }));
                    audit::record(store, ev);
                }
                _ => {}
            }
        }
        broker
    }

    /// 列出授权记忆；有 store 时以库为准（含已撤销条目，便于界面核对）。
    pub fn list_grants(&self, session_id: Option<&str>, include_revoked: bool) -> Vec<Value> {
        self.store
            .as_ref()
            .and_then(|s| s.list_permission_grants(session_id, include_revoked).ok())
            .unwrap_or_default()
    }

    /// 按条件软撤销授权，并刷新内存镜像。返回实际撤销条数。
    pub fn revoke_grants(
        &self,
        grant_id: Option<&str>,
        session_id: Option<&str>,
        kind: Option<&str>,
        server: Option<&str>,
        tool: Option<&str>,
        reason: Option<&str>,
    ) -> usize {
        let Some(store) = &self.store else {
            return 0;
        };
        if grant_id.is_none()
            && session_id.is_none()
            && kind.is_none()
            && server.is_none()
            && tool.is_none()
        {
            return 0;
        }
        let n = store
            .revoke_permission_grants(
                grant_id,
                session_id,
                kind,
                server,
                tool,
                Utc::now().timestamp_millis(),
            )
            .unwrap_or(0);
        if n == 0 {
            return 0;
        }
        self.rebuild_memory_from_store();
        let mut ev = AuditEvent::new(session_id.map(str::to_string), "permission.revoke");
        ev.detail = Some(json!({
            "revoked": n,
            "grantId": grant_id,
            "sessionId": session_id,
            "kind": kind,
            "server": server,
            "tool": tool,
            "reason": reason,
        }));
        audit::record(store, ev);
        store
            .append_client_event(
                session_id,
                None,
                "permission.revoked",
                true,
                &json!({ "revoked": n, "sessionId": session_id, "kind": kind }),
            )
            .ignore_with_log("客户端事件补记");
        n
    }

    /// 库是授权权威：撤销后按未撤销行重建内存镜像，防止内存残留。
    pub(crate) fn rebuild_memory_from_store(&self) {
        let Some(store) = &self.store else {
            return;
        };
        let rows = store
            .list_permission_grants(None, false)
            .unwrap_or_default();
        let mut grants = self.grants.lock_recover();
        for g in grants.values_mut() {
            *g = Grants::default();
        }
        for row in rows {
            if let Some(g) = grant_from_row(&row) {
                let sid = grant_session(&row);
                if let Some(e) = grants.get_mut(&sid) {
                    apply_grant(e, g);
                }
            }
        }
    }

    /// 把一次「本会话允许」写库并写审计。默认 origin=session，opt-in 时为 optin。
    pub(crate) fn persist_grant(&self, session_id: &str, grant: &Grant, source: Option<&str>) {
        let Some(store) = &self.store else {
            return;
        };
        let (kind, scope, server, tool) = grant_columns(grant);
        let id = uuid::Uuid::new_v4().to_string();
        let origin = if self.cross_restart {
            "optin"
        } else {
            "session"
        };
        if let Err(e) = store.upsert_permission_grant(GrantInput {
            id: &id,
            session_id,
            kind,
            scope: scope.as_deref(),
            server: server.as_deref(),
            tool: tool.as_deref(),
            source,
            origin,
        }) {
            log::warn!("授权记忆落库失败（kind={kind}）：{e}");
            return;
        }
        let mut ev = AuditEvent::new(Some(session_id.to_string()), "permission.grant");
        ev.detail = Some(json!({
            "kind": kind, "scope": scope, "server": server, "tool": tool,
            "origin": origin, "source": source,
        }));
        audit::record(store, ev);
        store
            .append_client_event(
                Some(session_id),
                None,
                "permission.granted",
                true,
                &json!({ "kind": kind, "scope": scope, "server": server, "tool": tool }),
            )
            .ignore_with_log("客户端事件补记");
        // 库写入成功后同步内存镜像；ask 中的写入是同一规则的幂等重放。
        if let Some(g) = grant_from_row(&json!({
            "kind": kind, "scope": scope, "server": server, "tool": tool,
        })) {
            let mut grants = self.grants.lock_recover();
            apply_grant(grants.entry(session_id.to_string()).or_default(), g);
        }
    }
}
