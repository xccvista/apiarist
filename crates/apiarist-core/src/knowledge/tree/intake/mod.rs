//! K08 仅取本机用户指定的来源。派生内容和出处同事务落库，不代替用户决定。
use super::*;
use crate::state::sha256_hex;
use rusqlite::{params, OptionalExtension, TransactionBehavior};
mod source;
mod watch;
pub(crate) use watch::{on_message, watch, watches};

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Target {
    pub node: String,
    pub aspect: String,
    pub limits: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub(crate) enum Source {
    Message { session: String, id: i64 },
    Research { id: String, line: usize },
    Code { id: String, line: usize },
    Execution { card: String, environment: String },
    ProjectFile { id: String },
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Selection {
    pub target: Target,
    pub source: Source,
    pub hash: String,
    pub truncated: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Origin {
    source: Source,
    hash: String,
    quote: String,
    reason: String,
    previous: Vec<String>,
    node_revision: i64,
}

impl Origin {
    pub(crate) fn project_source(&self) -> Option<&str> {
        match &self.source {
            Source::ProjectFile { id } => Some(id),
            _ => None,
        }
    }
}

pub(crate) fn submit(
    store: &Store,
    project: &str,
    spec: &str,
    baseline: i64,
    input: Selection,
) -> Result<Receipt> {
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let scope = db::Scope {
        conn: &tx,
        project,
        spec,
    };
    scope.active()?;
    let r = insert(&scope, Baseline::Tree(baseline), input)?;
    tx.commit()?;
    Ok(r)
}
enum Baseline {
    Tree(i64),
    Node(i64),
}
fn insert(scope: &db::Scope<'_>, baseline: Baseline, input: Selection) -> Result<Receipt> {
    let Selection {
        target,
        source,
        hash,
        truncated,
    } = input;
    let quote = source.read(scope, &hash)?;
    let fingerprint = source.fingerprint(&hash)?;
    let tree = scope.load()?;
    let node = tree.nodes.get(&target.node).context("问题不存在")?;
    let key = format!("intake:{fingerprint}");
    if let Some((revision, id)) = scope
        .conn
        .query_row(
            "SELECT e.revision,e.id
             FROM kn_intake i JOIN kn_tree_events e ON e.id=i.candidate
             WHERE i.spec_id=?1 AND i.fingerprint=?2",
            params![scope.spec, fingerprint],
            |r| Ok((r.get(0)?, r.get::<_, String>(1)?)),
        )
        .optional()?
    {
        let p = &tree.candidate(&id)?.input;
        ensure!(
            p.node == target.node && p.aspect == target.aspect && p.limits == target.limits,
            "片段已有其他归属或限制，请核对原候选"
        );
        return Ok(Receipt { revision, id });
    }
    ensure!(
        match baseline {
            Baseline::Tree(v) => v == tree.revision,
            Baseline::Node(v) => v == node.revision,
        },
        "知识基线已变化，请重新比对"
    );
    let (mut p, reason) = source.propose(&quote, target, &node.environment, truncated);
    let previous: Vec<_> = tree
        .candidates
        .iter()
        .filter(|(_, c)| {
            c.decision == Decision::Adopted
                && p.slot(&c.input)
                && p.environment() == c.input.environment()
        })
        .map(|(id, _)| id.clone())
        .collect();
    if let [id] = previous.as_slice() {
        // 相反观察只能走争议核对。仅同取值同限制的补证或明确目标变更可建议取代。
        let old = &tree.candidate(id)?.input;
        if (matches!(p.kind, Kind::Observation { card: Some(_), .. })
            && old.value == p.value
            && old.limits == p.limits)
            || (p.kind == Kind::Goal && quote.trim().starts_with("变更："))
        {
            p.replaces = Some(id.clone());
        }
    } else if !previous.is_empty() {
        p.draft = true;
    }
    let origin = Origin {
        source,
        hash,
        quote,
        reason: reason.into(),
        previous,
        node_revision: node.revision,
    };
    let req = Request {
        baseline: tree.revision,
        actor: Actor::Model,
        change: Change::Propose(p),
    };
    let receipt = Receipt {
        revision: tree.revision + 1,
        id: uuid::Uuid::new_v4().to_string(),
    };
    let proof = tree.check(scope, &req.change)?;
    scope.append(&key, &receipt, &req, proof)?;
    scope.conn.execute(
        "INSERT INTO kn_intake(spec_id,fingerprint,candidate,origin) VALUES(?1,?2,?3,?4)",
        params![
            scope.spec,
            fingerprint,
            receipt.id,
            serde_json::to_string(&origin)?
        ],
    )?;
    Ok(receipt)
}

pub(crate) fn attach(scope: &db::Scope<'_>, tree: &mut Preview) -> Result<()> {
    let mut stmt = scope
        .conn
        .prepare("SELECT candidate,origin FROM kn_intake WHERE spec_id=?1")?;
    let mut rows = stmt.query([scope.spec])?;
    while let Some(row) = rows.next()? {
        let id: String = row.get(0)?;
        tree.candidates.get_mut(&id).context("候选缺失")?.origin =
            Some(serde_json::from_str(&row.get::<_, String>(1)?)?);
    }
    Ok(())
}

pub(super) fn recheck(scope: &db::Scope<'_>, tree: &Preview, id: &str) -> Result<()> {
    let raw: Option<String> = scope
        .conn
        .query_row(
            "SELECT i.origin
             FROM kn_tree_events e LEFT JOIN kn_intake i ON i.candidate=e.id
             WHERE e.spec_id=?1 AND e.id=?2 AND e.op LIKE 'intake:%'",
            params![scope.spec, id],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(raw) = raw {
        let origin: Origin = serde_json::from_str(&raw)?;
        let p = &tree.candidate(id)?.input;
        ensure!(
            tree.nodes.get(&p.node).context("问题已移除")?.revision == origin.node_revision,
            "节点已变更，请重新比对"
        );
        ensure!(
            origin.source.read(scope, &origin.hash)? == origin.quote,
            "出处已变化"
        );
    }
    Ok(())
}
