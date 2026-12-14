//! 权限：请求列表与会话作用域回收。

use crate::logging::LogErr;

use crate::audit::{self, AuditEvent};
use crate::sync_ext::MutexExt;

use chrono::Utc;

use serde_json::{json, Value};

use super::*;

impl Broker {
    /// 列出待审批项（含历史状态），供视图在重启 / 重连后查询。
    pub fn list_requests(&self, state: Option<&str>) -> Vec<Value> {
        self.store
            .as_ref()
            .and_then(|s| s.list_permission_requests(state).ok())
            .unwrap_or_default()
    }

    /// 当前是否允许跨内核重启续用（供 `permission/list` 回显）。
    pub fn cross_restart(&self) -> bool {
        self.cross_restart
    }

    /// 从库恢复仍有效的授权记忆。默认关闭时**不调用**，避免静默继承旧权限。
    pub(crate) fn restore(&self) {
        let Some(store) = &self.store else {
            return;
        };
        if !self.cross_restart {
            return;
        }
        let rows = store
            .list_permission_grants(None, false)
            .unwrap_or_default();
        let mut grants = self.grants.lock_recover();
        grants.clear();
        for row in rows {
            if let Some(g) = grant_from_row(&row) {
                apply_grant(grants.entry(grant_session(&row)).or_default(), g);
            }
        }
    }

    /// 批准请求/答复本身入库但标记不可重放，避免重连后重复执行批准。
    pub(crate) fn record_approval_event(&self, session_id: &str, kind: &str, request_id: &str) {
        let Some(store) = &self.store else {
            return;
        };
        store
            .append_client_event(
                Some(session_id),
                None,
                kind,
                false,
                &json!({ "requestId": request_id, "sessionId": session_id }),
            )
            .ignore_with_log("客户端事件补记");
    }

    /// 工具定义 pin 变化 / server 重连 / 停用时，撤销该 server 在**所有会话**里的
    /// MCP 授权（ADR 0010 M4、M5）。不影响 fs / exec / env 的既有记忆。
    pub fn revoke_mcp(&self, server: &str) {
        let mut grants = self.grants.lock_recover();
        for g in grants.values_mut() {
            g.mcp.retain(|(s, _)| s != server);
        }
        drop(grants);
        if let Some(store) = &self.store {
            let n = store
                .revoke_permission_grants(
                    None,
                    None,
                    Some("mcp"),
                    Some(server),
                    None,
                    Utc::now().timestamp_millis(),
                )
                .unwrap_or(0);
            if n > 0 {
                self.rebuild_memory_from_store();
                let mut ev = AuditEvent::new(None, "permission.revoke");
                ev.detail = Some(
                    json!({ "kind": "mcp", "server": server, "revoked": n, "reason": "mcp-reload" }),
                );
                audit::record(store, ev);
            }
        }
    }

    /// 会话删除时清空其全部授权记忆（ADR 0013 D2：授权记忆随会话、删除级联）。
    ///
    /// 不清理会让已删除会话的凭证留在进程内；若将来按会话 id 复用或恢复会话，
    /// 旧权限会被静默继承，违反最小授权。
    pub fn revoke_session(&self, session_id: &str) {
        self.grants.lock_recover().remove(session_id);
        if let Some(store) = &self.store {
            let n = store
                .delete_permission_grants_for_session(session_id)
                .unwrap_or(0);
            let mut ev = AuditEvent::new(Some(session_id.to_string()), "permission.revoke");
            ev.detail =
                Some(json!({ "sessionId": session_id, "revoked": n, "reason": "session-delete" }));
            audit::record(store, ev);
            store
                .append_client_event(
                    Some(session_id),
                    None,
                    "permission.revoked",
                    true,
                    &json!({ "sessionId": session_id, "revoked": n }),
                )
                .ignore_with_log("客户端事件补记");
        }
    }
}
