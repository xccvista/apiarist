//! 保留本地原文，最多续用同一授权下有发送记录的上轮。每次外发重核版本、引用与预算。
use super::*;
use crate::state::MessageRow;

pub(super) fn cut(conn: &Connection, sid: &str) -> Result<()> {
    conn.execute(
        "INSERT OR REPLACE INTO kn_history_floor(session_id,through_id)
        SELECT ?1,COALESCE(MAX(id),0) FROM messages WHERE session_id=?1",
        [sid],
    )?;
    Ok(())
}
pub(crate) fn compact(store: &Store, sid: &str) -> Result<bool> {
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    if db::revision(&tx, sid)? == 0 {
        return Ok(false);
    }
    cut(&tx, sid)?;
    tx.commit()?;
    Ok(true)
}
pub(crate) fn history(store: &Store, sid: &str) -> Result<Vec<MessageRow>> {
    let mut rows = store.list_messages(sid, None)?;
    let conn = store.conn();
    let rev = db::revision(&conn, sid)?;
    if rev == 0 {
        return Ok(rows);
    }
    let floor: Option<i64> = conn.query_row(
        "SELECT MAX(through_id) FROM kn_history_floor WHERE session_id=?1",
        [sid],
        |r| r.get(0),
    )?;
    let mut users = rows
        .iter()
        .enumerate()
        .rev()
        .filter(|(_, r)| r.role == "user" && r.kind == "text");
    let Some((latest, _)) = users.next() else {
        return Ok(Vec::new());
    };
    let mut start = latest;
    if let Some((i, r)) = users.next() {
        if floor.is_some_and(|n| r.id > n) {
            let released = db::decision(&conn, sid, rev)?.0 == "null";
            let proven:bool=conn.query_row("SELECT EXISTS(SELECT 1 FROM kn_delivery_attempts WHERE session_id=?1 AND revision=?2 AND message_id=?3)",params![sid,rev,r.id],|r|r.get(0))?;
            if released || proven {
                start = i;
            }
        }
    }
    rows.drain(..start);
    rows.retain(|r| r.kind != "summary");
    Ok(rows)
}
fn compatible(
    conn: &Connection,
    d: &Delivery<'_>,
    stamp: &Stamp,
    refs: &BTreeSet<String>,
    previous: bool,
) -> Result<bool> {
    let mut q=conn.prepare("SELECT version,effective_hash,refs FROM kn_delivery_attempts WHERE session_id=?1 AND revision=?2
 AND message_id=CASE WHEN ?4 THEN (SELECT MAX(message_id) FROM kn_delivery_attempts WHERE session_id=?1 AND revision=?2 AND message_id<?3) ELSE ?3 END")?;
    let mut rows = q.query(params![
        d.sid,
        d.binding.revision,
        d.binding.message_id,
        previous
    ])?;
    let mut found = false;
    while let Some(row) = rows.next()? {
        let ids: BTreeSet<String> = serde_json::from_str(&row.get::<_, String>(2)?)?;
        if row.get::<_, String>(0)? != stamp.version
            || row.get::<_, String>(1)? != stamp.effective_hash
            || !ids.is_subset(refs)
        {
            return Ok(false);
        }
        found = true;
    }
    Ok(found)
}
pub(super) fn assemble(
    conn: &Connection,
    d: &Delivery<'_>,
    c: &Current,
    body: &Value,
    g: &Grant,
) -> Result<(Value, BTreeSet<String>)> {
    let messages = body["messages"].as_array().context("消息不可用")?;
    let at = messages
        .iter()
        .rposition(|m| m["role"] == "user")
        .context("缺少用户消息")?;
    let after = messages[at + 1..]
        .iter()
        .any(|m| m["role"] == "assistant" || m["role"] == "tool");
    let previous = messages[..at].iter().any(|m| m["role"] != "system");
    let mut result = project::assemble(body, &c.catalog, g, d.window);
    if previous {
        let keep = match &result {
            Ok((_, ids)) => compatible(conn, d, &c.stamp, ids, true)?,
            Err(_) => false,
        };
        if !keep {
            let mut clean = body.clone();
            let mut rows = messages[..at]
                .iter()
                .filter(|m| m["role"] == "system")
                .cloned()
                .collect::<Vec<_>>();
            rows.extend_from_slice(&messages[at..]);
            clean["messages"] = Value::Array(rows);
            result = project::assemble(&clean, &c.catalog, g, d.window);
        }
    }
    let (out, ids) = result?;
    if after {
        ensure!(
            compatible(conn, d, &c.stamp, &ids, false)?,
            "知识已变化，请从新一轮继续"
        );
    }
    Ok((out, ids))
}
