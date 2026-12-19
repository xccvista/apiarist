//! 每次用户决定保留独立修订。旧会话无记录等同未授权。
use super::{sha256_hex, EndpointRow};
use anyhow::{ensure, Result};
use rusqlite::{params, Connection};

pub(super) const MIGRATION_V36: &str = r#"
CREATE TABLE IF NOT EXISTS kn_bindings(
 session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
 revision INTEGER NOT NULL, decision TEXT NOT NULL, receiver TEXT NOT NULL,
 created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
 PRIMARY KEY(session_id,revision)
);
CREATE TABLE IF NOT EXISTS kn_delivery_attempts(
 id INTEGER PRIMARY KEY, session_id TEXT NOT NULL, revision INTEGER NOT NULL, message_id INTEGER NOT NULL,
 version TEXT NOT NULL, effective_hash TEXT NOT NULL, refs TEXT NOT NULL,
 created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
 FOREIGN KEY(session_id,revision) REFERENCES kn_bindings(session_id,revision) ON DELETE CASCADE
);
"#;
pub(crate) fn revision(conn: &Connection, sid: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(revision),0) FROM kn_bindings WHERE session_id=?1",
        [sid],
        |r| r.get(0),
    )?)
}
pub(crate) fn fingerprint(ep: &EndpointRow, model: &str) -> Result<String> {
    Ok(sha256_hex(&serde_json::to_vec(&(
        &ep.id,
        &ep.base_url,
        &ep.api_kind,
        &ep.api_key_ref,
        &ep.created_at,
        model,
    ))?))
}
pub(crate) fn check_session(conn: &Connection, sid: &str, project: &str) -> Result<()> {
    ensure!(
        conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM sessions s JOIN projects p ON p.id=s.project_id
 WHERE s.id=?1 AND p.id=?2 AND s.kind='main' AND s.status='active' AND p.status='active')",
            [sid, project],
            |r| r.get::<_, bool>(0)
        )?,
        "知识绑定不可用"
    );
    Ok(())
}
pub(crate) fn receiver(conn: &Connection, sid: &str) -> Result<String> {
    let (id,url,kind,key,created,model):(String,String,String,Option<String>,String,String)=conn.query_row(
 "SELECT e.id,e.base_url,e.api_kind,e.api_key_ref,e.created_at,s.model FROM sessions s JOIN model_endpoints e ON e.id=s.provider_ref WHERE s.id=?1",[sid],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))?;
    Ok(sha256_hex(&serde_json::to_vec(&(
        id, url, kind, key, created, model,
    ))?))
}
pub(crate) fn decision(conn: &Connection, sid: &str, rev: i64) -> Result<(String, String)> {
    Ok(conn.query_row(
        "SELECT decision,receiver FROM kn_bindings WHERE session_id=?1 AND revision=?2",
        params![sid, rev],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?)
}

pub(super) const MIGRATION_V37: &str = r#"
CREATE TABLE IF NOT EXISTS kn_history_floor(
 session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
 through_id INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS kn_scope_grants(
 scope_id TEXT NOT NULL REFERENCES scopes(id) ON DELETE CASCADE,
 revision INTEGER NOT NULL, receiver TEXT NOT NULL, decision TEXT NOT NULL, limits_json TEXT NOT NULL,
 PRIMARY KEY(scope_id,revision)
);
CREATE TABLE IF NOT EXISTS kn_worker_grants(
 session_id TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE,
 task_id TEXT NOT NULL REFERENCES tasks(id) ON DELETE CASCADE,
 epoch INTEGER NOT NULL, scope_id TEXT NOT NULL, revision INTEGER NOT NULL,
 FOREIGN KEY(scope_id,revision) REFERENCES kn_scope_grants(scope_id,revision)
);
CREATE INDEX IF NOT EXISTS kn_worker_task ON kn_worker_grants(task_id,epoch);
CREATE INDEX IF NOT EXISTS kn_attempt_message ON kn_delivery_attempts(session_id,message_id);
"#;
