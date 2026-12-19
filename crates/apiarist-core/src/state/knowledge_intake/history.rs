//! 待复核历史：保留、撤回与列表。撤回保留审计行，只从待复核列表移除。

use super::*;
use anyhow::ensure;
use rusqlite::TransactionBehavior;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ProjectHistoryRow {
    pub id: String,
    pub commit: String,
    pub subject: String,
    pub digest: String,
    pub retained_at: i64,
}

impl Store {
    pub(crate) fn retain_project_history(
        &self,
        project: &str,
        items: &[(String, String)],
    ) -> Result<Vec<ProjectHistoryRow>> {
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
        let mut ids = Vec::new();
        for (commit, subject) in items {
            let digest = sha256_hex(format!("{commit}\x1f{subject}").as_bytes());
            let existing = tx
                .query_row(
                    "SELECT id, retracted_at FROM kn_project_history
                     WHERE project_id=?1 AND digest=?2",
                    params![project, digest],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<i64>>(1)?)),
                )
                .optional()?;
            let id = match existing {
                Some((id, retracted_at)) => {
                    // 撤回后重新保留：清空撤回时间并刷新保留时间；仍在待复核时保持不变。
                    if retracted_at.is_some() {
                        tx.execute(
                            "UPDATE kn_project_history SET retracted_at=NULL, retained_at=?3
                             WHERE project_id=?1 AND id=?2",
                            params![project, id, now_ms()],
                        )?;
                    }
                    id
                }
                None => {
                    let id = uuid::Uuid::new_v4().to_string();
                    tx.execute(
                        "INSERT INTO kn_project_history(id,project_id,commit_sha,subject,digest,retained_at)
                         VALUES(?1,?2,?3,?4,?5,?6)",
                        params![id, project, commit, subject, digest, now_ms()],
                    )?;
                    id
                }
            };
            ids.push(id);
        }
        let mut out = Vec::new();
        for id in ids {
            let row = tx
                .query_row(
                    "SELECT id,commit_sha,subject,digest,retained_at FROM kn_project_history
                     WHERE project_id=?1 AND id=?2",
                    params![project, id],
                    |r| {
                        Ok(ProjectHistoryRow {
                            id: r.get(0)?,
                            commit: r.get(1)?,
                            subject: r.get(2)?,
                            digest: r.get(3)?,
                            retained_at: r.get(4)?,
                        })
                    },
                )
                .optional()?;
            if let Some(row) = row {
                out.push(row);
            }
        }
        tx.commit()?;
        Ok(out)
    }

    /// 撤回待复核历史：保留记录作审计，只标记 `retracted_at`。
    /// 已撤回的再次撤回视为成功（幂等），不存在或属于其他项目则拒绝。
    /// 返回本次真正从待复核移出的编号；已撤回的重复请求不计入。
    pub(crate) fn retract_project_history(
        &self,
        project: &str,
        ids: &[String],
    ) -> Result<Vec<String>> {
        ensure!(!ids.is_empty(), "请选择要撤回的待复核历史");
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
        let mut moved = Vec::with_capacity(ids.len());
        for id in ids {
            let retracted = tx
                .query_row(
                    "SELECT retracted_at FROM kn_project_history WHERE project_id=?1 AND id=?2",
                    params![project, id],
                    |r| r.get::<_, Option<i64>>(0),
                )
                .optional()?;
            ensure!(retracted.is_some(), "待复核记录不存在");
            if retracted.flatten().is_none() {
                tx.execute(
                    "UPDATE kn_project_history SET retracted_at=?3 WHERE project_id=?1 AND id=?2",
                    params![project, id, now_ms()],
                )?;
                moved.push(id.clone());
            }
        }
        tx.commit()?;
        Ok(moved)
    }

    pub(crate) fn list_project_history(&self, project: &str) -> Result<Vec<ProjectHistoryRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id,commit_sha,subject,digest,retained_at FROM kn_project_history
             WHERE project_id=?1 AND retracted_at IS NULL ORDER BY retained_at,id",
        )?;
        let rows = stmt.query_map([project], |r| {
            Ok(ProjectHistoryRow {
                id: r.get(0)?,
                commit: r.get(1)?,
                subject: r.get(2)?,
                digest: r.get(3)?,
                retained_at: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }
}
