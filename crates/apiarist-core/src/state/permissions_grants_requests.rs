//! Store 领域方法：permissions。

use super::*;
use anyhow::{Context, Result};
use rusqlite::params;
use serde_json::{json, Value};

impl Store {
    /// 写入 / 刷新一条会话授权记忆。唯一键沿用 v4 的表达式索引；重复批准只刷新
    /// `source` / `origin` 并清除撤销标记，不新增第二条等价授权。
    pub fn upsert_permission_grant(&self, grant: GrantInput<'_>) -> Result<()> {
        let GrantInput {
            id,
            session_id,
            kind,
            scope,
            server,
            tool,
            source,
            origin,
        } = grant;

        let conn = self.conn();
        conn.execute(
            "INSERT INTO permission_grants(
                id, session_id, kind, scope, server, tool,
                created_at, expires_at, revoked_at, source, origin
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, NULL, NULL, ?8, ?9)
             ON CONFLICT(session_id, kind, IFNULL(scope, ''), IFNULL(server, ''), IFNULL(tool, ''))
             DO UPDATE SET
                id = excluded.id, created_at = excluded.created_at,
                expires_at = NULL, revoked_at = NULL,
                source = excluded.source, origin = excluded.origin",
            params![
                id,
                session_id,
                kind,
                scope,
                server,
                tool,
                chrono::Utc::now().timestamp_millis(),
                source,
                origin
            ],
        )?;
        Ok(())
    }

    /// 列出授权记忆。默认只看未撤销的；`session_id=None` 表示全部会话。
    pub fn list_permission_grants(
        &self,
        session_id: Option<&str>,
        include_revoked: bool,
    ) -> Result<Vec<serde_json::Value>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, kind, scope, server, tool,
                    created_at, expires_at, revoked_at, source, origin
             FROM permission_grants
             WHERE (?1 IS NULL OR session_id = ?1)
               AND (?2 = 1 OR revoked_at IS NULL)
             ORDER BY created_at DESC, id DESC",
        )?;
        let rows = stmt.query_map(params![session_id, include_revoked], |r| {
            Ok(serde_json::json!({
                "id": r.get::<_, String>(0)?,
                "sessionId": r.get::<_, String>(1)?,
                "kind": r.get::<_, String>(2)?,
                "scope": r.get::<_, Option<String>>(3)?,
                "server": r.get::<_, Option<String>>(4)?,
                "tool": r.get::<_, Option<String>>(5)?,
                "createdAt": r.get::<_, i64>(6)?,
                "expiresAt": r.get::<_, Option<i64>>(7)?,
                "revokedAt": r.get::<_, Option<i64>>(8)?,
                "source": r.get::<_, Option<String>>(9)?,
                "origin": r.get::<_, String>(10)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    // ---------- change_sets（v16；diff 账本，FR-SESS-14）----------

    /// 软撤销授权记忆。至少一个过滤条件，避免误撤销全部。
    pub fn revoke_permission_grants(
        &self,
        grant_id: Option<&str>,
        session_id: Option<&str>,
        kind: Option<&str>,
        server: Option<&str>,
        tool: Option<&str>,
        at: i64,
    ) -> Result<usize> {
        let conn = self.conn();
        let n = conn.execute(
            "UPDATE permission_grants SET revoked_at = ?1
             WHERE revoked_at IS NULL
               AND (?2 IS NULL OR id = ?2)
               AND (?3 IS NULL OR session_id = ?3)
               AND (?4 IS NULL OR kind = ?4)
               AND (?5 IS NULL OR server = ?5)
               AND (?6 IS NULL OR tool = ?6)",
            params![at, grant_id, session_id, kind, server, tool],
        )?;
        Ok(n)
    }

    /// 写入一条待审批请求。oneshot sender 只在内存，库里保存的是可查询的请求事实。
    pub fn insert_permission_request(&self, req: PermissionRequestInput<'_>) -> Result<()> {
        let PermissionRequestInput {
            id,
            session_id,
            kind,
            summary,
            detail,
            scope,
            grant_json,
        } = req;

        let conn = self.conn();
        conn.execute(
            "INSERT INTO permission_requests(
                id, session_id, kind, summary, detail, scope, grant_json, state, created_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'pending', ?8)",
            params![
                id,
                session_id,
                kind,
                summary,
                detail,
                scope,
                grant_json,
                chrono::Utc::now().timestamp_millis()
            ],
        )?;
        Ok(())
    }

    /// 结束一条待审批项：`state` 取 resolved / cancelled / timeout，`decision` 可空。
    pub fn resolve_permission_request(
        &self,
        id: &str,
        state: &str,
        decision: Option<&str>,
    ) -> Result<usize> {
        let conn = self.conn();
        Ok(conn.execute(
            "UPDATE permission_requests SET state = ?2, decision = ?3, resolved_at = ?4
             WHERE id = ?1 AND state = 'pending'",
            params![id, state, decision, chrono::Utc::now().timestamp_millis()],
        )?)
    }

    /// 列出待审批项；`state=None` 表示不限状态。
    pub fn list_permission_requests(&self, state: Option<&str>) -> Result<Vec<Value>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, session_id, kind, summary, detail, scope, grant_json,
                    state, decision, created_at, resolved_at
             FROM permission_requests
             WHERE (?1 IS NULL OR state = ?1)
             ORDER BY created_at DESC",
        )?;
        let rows = stmt.query_map(params![state], |r| {
            Ok(json!({
                "requestId": r.get::<_, String>(0)?,
                "sessionId": r.get::<_, String>(1)?,
                "kind": r.get::<_, String>(2)?,
                "summary": r.get::<_, String>(3)?,
                "detail": r.get::<_, String>(4)?,
                "scope": r.get::<_, String>(5)?,
                "grant": r.get::<_, Option<String>>(6)?,
                "state": r.get::<_, String>(7)?,
                "decision": r.get::<_, Option<String>>(8)?,
                "createdAt": r.get::<_, i64>(9)?,
                "resolvedAt": r.get::<_, Option<i64>>(10)?,
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn create_scope(&self, scope: ScopeInput<'_>) -> Result<ScopeRow> {
        let ScopeInput {
            project_id,
            name,
            mode,
            join_semantics,
            max_tasks,
            concurrency,
            budget,
            source,
            notify_session,
            isolation,
        } = scope;

        anyhow::ensure!(!name.trim().is_empty(), "编排名称不能为空");
        anyhow::ensure!((1..=5).contains(&max_tasks), "max_tasks 取值 1–5");
        anyhow::ensure!((1..=5).contains(&concurrency), "concurrency 取值 1–5");
        // 取值校验收口在这里（RPC / CLI 只透传）。字面量而非常量：state 是最底层，
        // 不反向依赖 worktree 域；常量的家在 `crate::worktree::ISOLATION_WORKTREE`。
        anyhow::ensure!(
            matches!(isolation, "none" | "worktree"),
            "isolation 取值：none | worktree"
        );
        let id = uuid::Uuid::new_v4().to_string();
        {
            let conn = self.conn();
            let exists: i64 = conn.query_row(
                "SELECT COUNT(*) FROM projects WHERE id = ?1",
                params![project_id],
                |r| r.get(0),
            )?;
            anyhow::ensure!(exists > 0, "项目不存在: {project_id}");
            let now = now_ms();
            conn.execute(
                "INSERT INTO scopes(id, project_id, name, mode, join_semantics, status,
                                    max_tasks, concurrency, budget_json, source, notify_session,
                                    isolation, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'running', ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?12)",
                params![
                    id,
                    project_id,
                    name.trim(),
                    mode,
                    join_semantics,
                    max_tasks,
                    concurrency,
                    budget.to_string(),
                    source,
                    notify_session,
                    isolation,
                    now
                ],
            )?;
        }
        self.get_scope(&id)?.context("编排写入后读不回")
    }

    /// 启动时把上次进程遗留的 pending 全部标为 timeout（sender 已随进程消失）。
    /// 返回被标记的请求 id，供内核推 `permission/resolved` 让视图清卡片。
    pub fn expire_pending_requests(&self) -> Result<Vec<String>> {
        let conn = self.conn();
        let mut stmt =
            conn.prepare("SELECT id FROM permission_requests WHERE state = 'pending'")?;
        let ids = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(stmt);
        if !ids.is_empty() {
            conn.execute(
                "UPDATE permission_requests SET state = 'timeout', decision = NULL, resolved_at = ?1
                 WHERE state = 'pending'",
                params![chrono::Utc::now().timestamp_millis()],
            )?;
        }
        Ok(ids)
    }
}
