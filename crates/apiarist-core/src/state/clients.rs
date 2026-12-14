//! Store 领域方法：clients。

use super::*;
use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, OptionalExtension};

impl Store {
    /// 追加一条客户端事件。`replayable=false` 的事件入库但不参与增量拉取，
    /// 用于「批准事件不重放」语义。
    pub fn append_client_event(
        &self,
        session_id: Option<&str>,
        project_id: Option<&str>,
        kind: &str,
        replayable: bool,
        payload: &serde_json::Value,
    ) -> Result<i64> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO client_events(at, session_id, project_id, kind, replayable, payload_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                chrono::Utc::now().timestamp_millis(),
                session_id,
                project_id,
                kind,
                if replayable { 1 } else { 0 },
                serde_json::to_string(payload)?,
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// 按游标拉取可重放事件：语义 `(after, after + limit]`，不含批准类事件。
    pub fn client_events_after(&self, after: i64, limit: i64) -> Result<Vec<serde_json::Value>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT seq, at, session_id, project_id, kind, payload_json
             FROM client_events
             WHERE seq > ?1 AND replayable = 1
             ORDER BY seq ASC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![after, limit], |r| {
            Ok(serde_json::json!({
                "seq": r.get::<_, i64>(0)?,
                "at": r.get::<_, i64>(1)?,
                "sessionId": r.get::<_, Option<String>>(2)?,
                "projectId": r.get::<_, Option<String>>(3)?,
                "kind": r.get::<_, String>(4)?,
                "payload": serde_json::from_str::<serde_json::Value>(&r.get::<_, String>(5)?)
                    .unwrap_or(serde_json::Value::Null),
            }))
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    /// 当前事件水位（含不可重放的批准事件）；作为客户端游标上限。
    pub fn client_max_seq(&self) -> Result<i64> {
        let conn = self.conn();
        let n: Option<i64> =
            conn.query_row("SELECT MAX(seq) FROM client_events", [], |r| r.get(0))?;
        Ok(n.unwrap_or(0))
    }

    pub fn client_cursor_get(&self, client_id: &str) -> Result<i64> {
        let conn = self.conn();
        let n: Option<i64> = conn
            .query_row(
                "SELECT last_seq FROM client_cursors WHERE client_id = ?1",
                params![client_id],
                |r| r.get(0),
            )
            .optional()?;
        Ok(n.unwrap_or(0))
    }

    pub fn client_cursor_set(&self, client_id: &str, seq: i64) -> Result<()> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO client_cursors(client_id, last_seq, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(client_id) DO UPDATE SET last_seq = excluded.last_seq, updated_at = excluded.updated_at",
            params![client_id, seq, chrono::Utc::now().timestamp_millis()],
        )?;
        Ok(())
    }

    // ---------- v15：待审批项（permission_requests）----------

    /// 端点行字段天然互不相关（id/地址/鉴权/模型表/默认标记），拆参数结构体反而割裂语义，
    /// 且本方法是端点表的唯一写入口，保持 8 参数平铺。
    pub fn upsert_endpoint(&self, ep: EndpointInput<'_>) -> Result<()> {
        let EndpointInput {
            id,
            name,
            base_url,
            api_kind,
            api_key_ref,
            models,
            make_default,
        } = ep;

        let now = Utc::now().to_rfc3339();
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if make_default {
            tx.execute("UPDATE model_endpoints SET is_default = 0", [])?;
        }
        tx.execute(
            "INSERT INTO model_endpoints(id, name, base_url, api_kind, api_key_ref, models_json, is_default, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(id) DO UPDATE SET
               name = excluded.name, base_url = excluded.base_url, api_kind = excluded.api_kind,
               api_key_ref = excluded.api_key_ref, models_json = excluded.models_json,
               is_default = excluded.is_default",
            params![
                id,
                name,
                base_url,
                api_kind,
                api_key_ref,
                serde_json::to_string(models)?,
                if make_default { 1 } else { 0 },
                now
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn list_endpoints(&self) -> Result<Vec<EndpointRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, base_url, api_kind, api_key_ref, models_json, is_default, created_at
             FROM model_endpoints ORDER BY is_default DESC, created_at ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let models_json: Option<String> = r.get(5)?;
                Ok(EndpointRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    base_url: r.get(2)?,
                    api_kind: r.get(3)?,
                    api_key_ref: r.get(4)?,
                    models: models_json
                        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
                        .unwrap_or_default(),
                    is_default: r.get::<_, i64>(6)? != 0,
                    created_at: r.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn get_endpoint(&self, id: &str) -> Result<Option<EndpointRow>> {
        Ok(self.list_endpoints()?.into_iter().find(|e| e.id == id))
    }

    pub fn default_endpoint(&self) -> Result<Option<EndpointRow>> {
        Ok(self.list_endpoints()?.into_iter().find(|e| e.is_default))
    }

    pub fn set_default_endpoint(&self, id: &str) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        tx.execute("UPDATE model_endpoints SET is_default = 0", [])?;
        let n = tx.execute(
            "UPDATE model_endpoints SET is_default = 1 WHERE id = ?1",
            params![id],
        )?;
        anyhow::ensure!(n > 0, "模型端点不存在: {id}");
        tx.commit()?;
        Ok(())
    }

    /// 删除模型端点（v26）：同一事务内处理引用，避免会话悬挂在已删端点上。
    ///
    /// - 绑定了该端点的会话解绑（`provider_ref`/`model` 置 NULL）：
    ///   `run_prompt` 对未绑定会话会自动绑默认端点，用户无需手工修复；
    /// - 删掉的是默认端点时，把剩余的第一个端点提为默认（无剩余则留空）。
    pub fn delete_endpoint(&self, id: &str) -> Result<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let was_default: i64 = tx.query_row(
            "SELECT COUNT(*) FROM model_endpoints WHERE id = ?1 AND is_default = 1",
            params![id],
            |r| r.get(0),
        )?;
        let n = tx.execute("DELETE FROM model_endpoints WHERE id = ?1", params![id])?;
        anyhow::ensure!(n > 0, "模型端点不存在: {id}");
        tx.execute(
            "UPDATE sessions SET provider_ref = NULL, model = NULL, updated_at = ?2
             WHERE provider_ref = ?1",
            params![id, Utc::now().to_rfc3339()],
        )?;
        if was_default > 0 {
            // 无剩余端点时子查询为空，UPDATE 自然空跑。
            tx.execute(
                "UPDATE model_endpoints SET is_default = 1
                 WHERE id = (SELECT id FROM model_endpoints ORDER BY rowid LIMIT 1)",
                [],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    // ---------- projects（v6）----------
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests_common::temp_dir;

    /// v26：删端点 = 解绑引用它的会话 + 默认标记顺延，避免会话悬挂在已删端点上。
    #[test]
    fn delete_endpoint_unbinds_sessions_and_promotes_default() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).expect("临时库");
        let models: Vec<String> = vec!["m1".into()];
        for (id, make_default) in [("ep-primary", true), ("ep-backup", false)] {
            store
                .upsert_endpoint(EndpointInput {
                    id,
                    name: id,
                    base_url: "http://127.0.0.1:1",
                    api_kind: "openai_compatible",
                    api_key_ref: None,
                    models: &models,
                    make_default,
                })
                .expect("写端点");
        }
        let sid = store
            .create_session(
                "悬挂会话",
                Some("ep-primary"),
                Some("m1"),
                None,
                None,
                "main",
            )
            .expect("建会话")
            .id;

        store.delete_endpoint("ep-primary").expect("删端点");

        let sess = store.get_session(&sid).expect("读会话").expect("会话存在");
        assert_eq!(sess.provider_ref, None, "会话应解绑已删端点");
        assert_eq!(sess.model, None);
        assert_eq!(
            store.default_endpoint().expect("读默认").map(|e| e.id),
            Some("ep-backup".to_string()),
            "默认标记应顺延到剩余端点"
        );
    }
}
