//! Store 领域方法：audit。

use super::*;
use anyhow::Result;
use rusqlite::params;

impl Store {
    /// 追加一条审计事件（只追加；失败由调用方决定是否阻断，见 `audit::record`）。
    pub fn append_audit_event(&self, ev: &crate::audit::AuditEvent) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO audit_events(id, at, session_id, action, path, approval, hash_before, hash_after, detail_json, project_id)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, (SELECT project_id FROM sessions WHERE id = ?3))",
            params![
                ev.id,
                ev.at,
                ev.session_id,
                ev.action,
                ev.path,
                ev.approval.map(|a| a.as_str()),
                ev.hash_before,
                ev.hash_after,
                ev.detail.as_ref().map(|d| d.to_string()),
            ],
        )?;
        Ok(())
    }

    // ---------- permission_grants（ADR 0013 D2；v14 起真正读写）----------

    /// 按项目范围过滤的审计查询；`project_id` 为 `None` 时不限制项目。
    pub fn list_audit_events_scoped(
        &self,
        filter: &AuditFilter<'_>,
        project_id: Option<&str>,
    ) -> Result<Vec<AuditRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, at, session_id, action, path, approval, hash_before, hash_after,
                    detail_json
             FROM audit_events
             WHERE (?1 IS NULL OR session_id = ?1)
               AND (?2 IS NULL OR action = ?2 OR action LIKE ?2 || '.%')
               AND (?3 IS NULL
                    OR IFNULL(path, '') LIKE '%' || ?3 || '%'
                    OR IFNULL(session_id, '') LIKE '%' || ?3 || '%'
                    OR action LIKE '%' || ?3 || '%')
               AND (?6 IS NULL OR project_id = ?6)
             ORDER BY at DESC, id DESC LIMIT ?4 OFFSET ?5",
        )?;
        let rows = stmt
            .query_map(
                params![
                    filter.session_id,
                    filter.action,
                    filter.query,
                    filter.limit,
                    filter.offset,
                    project_id
                ],
                audit_from_row,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 不按项目限制的审计查询（原调用点保持不动）。
    pub fn list_audit_events(&self, filter: &AuditFilter<'_>) -> Result<Vec<AuditRow>> {
        self.list_audit_events_scoped(filter, None)
    }

    pub fn count_audit_events_scoped(
        &self,
        filter: &AuditFilter<'_>,
        project_id: Option<&str>,
    ) -> Result<i64> {
        let conn = self.conn();
        let n = conn.query_row(
            "SELECT COUNT(*) FROM audit_events
             WHERE (?1 IS NULL OR session_id = ?1)
               AND (?2 IS NULL OR action = ?2 OR action LIKE ?2 || '.%')
               AND (?3 IS NULL
                    OR IFNULL(path, '') LIKE '%' || ?3 || '%'
                    OR IFNULL(session_id, '') LIKE '%' || ?3 || '%'
                    OR action LIKE '%' || ?3 || '%')
               AND (?4 IS NULL OR project_id = ?4)",
            params![filter.session_id, filter.action, filter.query, project_id],
            |r| r.get(0),
        )?;
        Ok(n)
    }

    pub fn count_audit_events(&self, filter: &AuditFilter<'_>) -> Result<i64> {
        self.count_audit_events_scoped(filter, None)
    }

    // ---------- 能力账本（v13）----------
}
