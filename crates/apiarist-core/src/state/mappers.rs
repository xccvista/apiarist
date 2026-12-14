//! Store 领域方法：mappers。

use super::*;

impl Store {
    pub(super) fn map_change_set_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<ChangeSetRow> {
        Ok(ChangeSetRow {
            id: r.get(0)?,
            project_id: r.get(1)?,
            session_id: r.get(2)?,
            task_id: r.get(3)?,
            path: r.get(4)?,
            dir: r.get(5)?,
            kind: r.get(6)?,
            hash_before: r.get(7)?,
            hash_after: r.get(8)?,
            additions: r.get(9)?,
            deletions: r.get(10)?,
            bytes: r.get(11)?,
            truncated: r.get::<_, i64>(12)? != 0,
            created_at: r.get(13)?,
            before_text: r.get(14)?,
            after_text: r.get(15)?,
        })
    }

    pub(super) fn pack_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<IndustryPackRow> {
        Ok(IndustryPackRow {
            id: r.get(0)?,
            name: r.get(1)?,
            version: r.get(2)?,
            industry: r.get(3)?,
            summary: r.get(4)?,
            rev: r.get(5)?,
            digest: r.get(6)?,
            deleted: r.get::<_, i64>(7)? != 0,
            draft_rev: r.get(8)?,
            project_count: r.get(9)?,
            created_at: r.get(10)?,
            updated_at: r.get(11)?,
        })
    }
}
