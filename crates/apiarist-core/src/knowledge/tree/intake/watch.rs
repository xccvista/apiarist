use super::*;

pub(crate) fn watch(
    store: &Store,
    project: &str,
    spec: &str,
    baseline: i64,
    session: &str,
    target: Option<&Target>,
) -> Result<()> {
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let scope = db::Scope {
        conn: &tx,
        project,
        spec,
    };
    scope.active()?;
    tx.query_row(
        "SELECT 1 FROM sessions WHERE project_id=?1 AND id=?2 AND kind='main'",
        [project, session],
        |_| Ok(()),
    )
    .context("主会话不可用")?;
    tx.execute(
        "DELETE FROM kn_watch WHERE session_id=?1 AND spec_id=?2",
        [session, spec],
    )?;
    if let Some(target) = target {
        let tree = scope.load()?;
        ensure!(baseline == tree.revision, "知识基线已变化");
        ensure!(!target.aspect.trim().is_empty(), "需要指定方面");
        let node = tree.nodes.get(&target.node).context("问题不存在")?;
        tx.execute(
            "INSERT INTO kn_watch(session_id,spec_id,project_id,target,node_revision,after_id)
             VALUES(?1,?2,?3,?4,?5,COALESCE((SELECT MAX(id)
             FROM messages),0))",
            params![
                session,
                spec,
                project,
                serde_json::to_string(target)?,
                node.revision
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

/// 仅在主会话收到新用户原话后调用。关闭、重绑和入库串行化。
pub(crate) fn on_message(store: &Store, session: &str, id: i64) -> Result<()> {
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let Some((project, spec, raw, revision, body)) = tx
        .query_row(
            "SELECT w.project_id,w.spec_id,w.target,w.node_revision,m.content
             FROM kn_watch w JOIN messages m ON m.session_id=w.session_id
             WHERE w.session_id=?1 AND m.id=?2 AND m.id>w.after_id
             AND m.role='user' AND m.kind='text'",
            params![session, id],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()?
    else {
        return Ok(());
    };
    let target: Target = serde_json::from_str(&raw)?;
    let scope = db::Scope {
        conn: &tx,
        project: &project,
        spec: &spec,
    };
    scope.active()?;
    insert(
        &scope,
        Baseline::Node(revision),
        Selection {
            target,
            source: Source::Message {
                session: session.into(),
                id,
            },
            hash: sha256_hex(body.as_bytes()),
            truncated: false,
        },
    )?;
    tx.commit()?;
    Ok(())
}

/// 只对本机所有者的整理页显示本需求已有的会话提案授权。
pub(crate) fn watches(
    store: &Store,
    project: &str,
    spec: &str,
) -> Result<BTreeMap<String, Target>> {
    let guard = store.conn();
    let scope = db::Scope {
        conn: &guard,
        project,
        spec,
    };
    scope.active()?;
    let mut stmt = guard.prepare(
        "SELECT w.session_id,w.target FROM kn_watch w JOIN sessions s ON s.id=w.session_id
 WHERE w.project_id=?1 AND s.project_id=?1 AND w.spec_id=?2 AND s.kind='main'",
    )?;
    let mut rows = stmt.query([project, spec])?;
    let mut result = BTreeMap::new();
    while let Some(row) = rows.next()? {
        result.insert(
            row.get(0)?,
            serde_json::from_str(&row.get::<_, String>(1)?)?,
        );
    }
    Ok(result)
}
