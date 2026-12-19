use super::*;

pub(super) fn excerpt<'a>(text: &'a str, hash: &str, start: i64, end: i64) -> Option<&'a str> {
    if sha256_hex(text.as_bytes()) != hash {
        return None;
    }
    text.get(usize::try_from(start).ok()?..usize::try_from(end).ok()?)
        .filter(|part| !part.trim().is_empty())
}

pub(super) fn current(db: &Connection, project: &str, req: &str, rev: &str) -> Result<bool> {
    Ok(db.query_row(
        "SELECT EXISTS(SELECT 1 FROM spec_requirements q
        JOIN spec_revisions r ON q.spec_rev_id=r.id JOIN specs s ON r.spec_id=s.id
        WHERE s.project_id=?1 AND s.status='active' AND q.id=?2 AND r.id=?3
        AND r.rev=(SELECT MAX(rev) FROM spec_revisions WHERE spec_id=s.id))",
        params![project, req, rev],
        |r| r.get(0),
    )?)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Item {
    id: String,
    pub(super) revision: i64,
    pub(super) state: String,
    session_id: String,
    message_id: i64,
    start: i64,
    end: i64,
    quote: String,
    requirement_id: Option<String>,
    spec_revision_id: Option<String>,
}

// 先按当前归属与可读原文过滤，再构造结果。不可用的记录不产生占位或计数。
fn visible(db: &Connection, project: &str, id: Option<&str>) -> Result<Vec<Item>> {
    let mut stmt = db.prepare(
        "SELECT i.id,i.revision,i.state,i.session,i.message,i.start,i.end,
               i.digest,m.content,i.requirement,i.spec_rev
        FROM requirement_sources i JOIN sessions s ON s.id=i.session AND s.project_id=i.project
        JOIN messages m ON m.session_id=s.id AND m.id=i.message AND m.revision=i.msg_rev
        WHERE i.project=?1 AND (?2 IS NULL OR i.id=?2) AND s.kind='main'
        AND m.role='user' AND m.kind='text' ORDER BY i.rowid",
    )?;
    let mut rows = stmt.query(params![project, id])?;
    let mut items = Vec::new();
    while let Some(row) = rows.next()? {
        let (start, end) = (row.get(5)?, row.get(6)?);
        let text: String = row.get(8)?;
        let hash: String = row.get(7)?;
        let Some(part) = excerpt(&text, &hash, start, end) else {
            continue;
        };
        let mut item = Item {
            id: row.get(0)?,
            revision: row.get(1)?,
            state: row.get(2)?,
            session_id: row.get(3)?,
            message_id: row.get(4)?,
            start,
            end,
            quote: part.to_owned(),
            requirement_id: row.get(9)?,
            spec_revision_id: row.get(10)?,
        };
        if let (Some(req), Some(rev)) = (&item.requirement_id, &item.spec_revision_id) {
            if !current(db, project, req, rev)? {
                item.state = "stale".into();
                item.requirement_id = None;
                item.spec_revision_id = None;
            }
        }
        items.push(item);
    }
    Ok(items)
}
pub(super) fn one(db: &Connection, project: &str, id: &str) -> Result<Item> {
    visible(db, project, Some(id))?
        .pop()
        .context("来源不可用，请重新核对权限和原文")
}
pub(super) fn list(db: &Connection, project: &str) -> Result<Value> {
    Ok(json!({"projectId":project,"items":visible(db,project,None)?}))
}
