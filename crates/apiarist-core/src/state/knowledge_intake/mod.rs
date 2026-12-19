//! v41：项目接入的当前来源摘要、待复核历史与专用需求映射。
mod history;

pub(crate) use history::*;

use super::*;
use anyhow::{ensure, Context};
use rusqlite::TransactionBehavior;

pub(crate) const MIGRATION_V41: &str = r#"
CREATE TABLE IF NOT EXISTS kn_project_intake(
 project_id TEXT PRIMARY KEY REFERENCES projects(id) ON DELETE CASCADE,
 spec_id TEXT NOT NULL UNIQUE REFERENCES specs(id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS kn_project_sources(
 id TEXT PRIMARY KEY,
 project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
 spec_id TEXT NOT NULL REFERENCES specs(id) ON DELETE CASCADE,
 root TEXT NOT NULL, path TEXT NOT NULL, digest TEXT NOT NULL,
 bytes INTEGER NOT NULL, lines INTEGER NOT NULL, created_at INTEGER NOT NULL,
 UNIQUE(spec_id,path,digest)
);
CREATE TABLE IF NOT EXISTS kn_project_history(
 id TEXT PRIMARY KEY,
 project_id TEXT NOT NULL REFERENCES projects(id) ON DELETE CASCADE,
 commit_sha TEXT NOT NULL, subject TEXT NOT NULL, digest TEXT NOT NULL,
 retained_at INTEGER NOT NULL, UNIQUE(project_id,digest)
);
"#;

/// v42：待复核历史撤回。`retracted_at` 非空表示用户已撤回，记录保留作审计，
/// 不再列入待复核；重新保留同一提交会清空撤回时间。
pub(crate) const MIGRATION_V42: &str = r#"
ALTER TABLE kn_project_history ADD COLUMN retracted_at INTEGER;
"#;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectSourceRow {
    pub id: String,
    pub project_id: String,
    pub spec_id: String,
    pub root: String,
    pub path: String,
    pub digest: String,
    pub bytes: i64,
    pub lines: i64,
    pub created_at: i64,
}

pub(crate) struct SourceInput<'a> {
    pub project: &'a str,
    pub spec: &'a str,
    pub root: &'a str,
    pub path: &'a str,
    pub digest: &'a str,
    pub bytes: i64,
    pub lines: i64,
}

pub(crate) fn source_on(
    conn: &Connection,
    project: &str,
    spec: &str,
    id: &str,
) -> Result<Option<ProjectSourceRow>> {
    Ok(conn
        .query_row(
            "SELECT id,project_id,spec_id,root,path,digest,bytes,lines,created_at
             FROM kn_project_sources WHERE project_id=?1 AND spec_id=?2 AND id=?3",
            params![project, spec, id],
            |r| {
                Ok(ProjectSourceRow {
                    id: r.get(0)?,
                    project_id: r.get(1)?,
                    spec_id: r.get(2)?,
                    root: r.get(3)?,
                    path: r.get(4)?,
                    digest: r.get(5)?,
                    bytes: r.get(6)?,
                    lines: r.get(7)?,
                    created_at: r.get(8)?,
                })
            },
        )
        .optional()?)
}

impl Store {
    pub(crate) fn ensure_project_intake_spec(&self, project: &str) -> Result<String> {
        let mut guard = self.conn();
        let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let active = tx
            .query_row(
                "SELECT 1 FROM projects WHERE id=?1 AND status='active'",
                [project],
                |_| Ok(()),
            )
            .optional()?;
        ensure!(active.is_some(), "项目不存在或不可用");
        if let Some(id) = tx
            .query_row(
                "SELECT spec_id FROM kn_project_intake WHERE project_id=?1",
                [project],
                |r| r.get::<_, String>(0),
            )
            .optional()?
        {
            tx.commit()?;
            return Ok(id);
        }
        let spec = uuid::Uuid::new_v4().to_string();
        tx.execute(
            "INSERT INTO specs(id,project_id,name,status,created_at) VALUES(?1,?2,'项目现状','active',?3)",
            params![spec, project, now_ms()],
        )?;
        tx.execute(
            "INSERT INTO kn_project_intake(project_id,spec_id) VALUES(?1,?2)",
            params![project, spec],
        )?;
        tx.commit()?;
        Ok(spec)
    }

    pub(crate) fn ensure_project_source(&self, input: SourceInput<'_>) -> Result<ProjectSourceRow> {
        let SourceInput {
            project,
            spec,
            root,
            path,
            digest,
            bytes,
            lines,
        } = input;
        ensure!(
            !path.trim().is_empty() && !digest.trim().is_empty(),
            "来源信息不完整"
        );
        let mut guard = self.conn();
        let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let belongs: Option<String> = tx
            .query_row("SELECT project_id FROM specs WHERE id=?1", [spec], |r| {
                r.get(0)
            })
            .optional()?;
        ensure!(belongs.as_deref() == Some(project), "需求不属于该项目");
        let existing = tx
            .query_row(
                "SELECT id FROM kn_project_sources WHERE spec_id=?1 AND path=?2 AND digest=?3",
                params![spec, path, digest],
                |r| r.get::<_, String>(0),
            )
            .optional()?;
        let id = match existing {
            Some(id) => id,
            None => {
                let id = uuid::Uuid::new_v4().to_string();
                tx.execute(
                    "INSERT INTO kn_project_sources(id,project_id,spec_id,root,path,digest,bytes,lines,created_at)
                     VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
                    params![id, project, spec, root, path, digest, bytes, lines, now_ms()],
                )?;
                id
            }
        };
        tx.commit()?;
        drop(guard);
        source_on(&self.conn(), project, spec, &id)?.context("来源写入后读不回")
    }
}
