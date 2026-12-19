//! 绑定由本地用户决定。端点只能取得授权后的数据片段，不能调用读取门面。
mod history;
mod project;
pub(crate) mod scope;
use super::{
    publication::{Authority, Current, Publications, Right, Stamp},
    tree::Actor,
};
use crate::state::{knowledge_binding as db, knowledge_tree::Scope, EndpointRow, Store};
use anyhow::{ensure, Context, Result};
pub(crate) use history::{compact, history};
use rusqlite::{params, Connection, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Grant {
    spec_id: String,
    stamp: Stamp,
    primary: String,
    #[serde(default)]
    references: BTreeSet<String>,
    sentences: BTreeSet<String>,
    sources: BTreeSet<String>,
    budget_bytes: usize,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Set {
    session_id: String,
    project_id: String,
    baseline: i64,
    receiver: String,
    grant: Value,
}

// 仅为内核计算有效集合，模型授权必须另外通过 project 的逐句交集。
struct Reducer;
impl Authority for Reducer {
    fn subject(&self) -> &str {
        "local-projection"
    }
    fn actor(&self) -> Actor {
        Actor::User
    }
    fn allows(&self, _: &str, _: &str, right: Right<'_>) -> bool {
        matches!(
            right,
            Right::Read | Right::Node(_) | Right::Asset(_) | Right::Source(_)
        )
    }
}
fn current(
    store: &Store,
    conn: &Connection,
    project: &str,
    g: &Grant,
    expected: Option<&Stamp>,
) -> Result<Current> {
    let scope = Scope {
        conn,
        project,
        spec: &g.spec_id,
    };
    scope.active()?;
    Publications {
        store,
        project,
        spec: &g.spec_id,
        authority: &Reducer,
    }
    .current_on(&scope, expected)?
    .context("知识绑定不可用")
}
fn validate(store: &Store, conn: &Connection, project: &str, g: &Grant) -> Result<()> {
    let c = current(store, conn, project, g, Some(&g.stamp))?;
    let mut sources = BTreeSet::new();
    for id in &g.sentences {
        let line = c.catalog.sentences.get(id).context("知识绑定不可用")?;
        ensure!(
            line.node == g.primary || g.references.contains(&line.node),
            "知识绑定不可用"
        );
        sources.extend(line.origins.iter().map(|o| o.reference.clone()));
        if let Some(p) = &line.proof {
            sources.insert(p.evidence.clone());
        }
    }
    ensure!(
        g.sources.is_subset(&sources)
            && !g.references.contains(&g.primary)
            && c.catalog.nodes.contains_key(&g.primary)
            && g.references
                .iter()
                .all(|id| c.catalog.nodes.contains_key(id)),
        "知识绑定不可用"
    );
    Ok(())
}
pub(crate) fn binding(store: &Store, method: &str, p: &Value) -> Result<Value> {
    let sid = p["sessionId"].as_str().context("需要会话")?;
    let project = p["projectId"].as_str().context("需要项目")?;
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    db::check_session(&tx, sid, project)?;
    let rev = db::revision(&tx, sid)?;
    if method == "knowledge/binding/get" {
        let (name, endpoint, model): (String, Option<String>, Option<String>) = tx.query_row(
            "SELECT s.name,e.name,s.model FROM sessions s LEFT JOIN model_endpoints e ON e.id=s.provider_ref WHERE s.id=?1",
            [sid], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        let receiver = if endpoint.is_some() && model.is_some() {
            Some(db::receiver(&tx, sid)?)
        } else {
            None
        };
        let mut bound = false;
        let mut grant = Value::Null;
        if rev > 0 {
            let (raw, prior) = db::decision(&tx, sid, rev)?;
            bound = raw != "null";
            if Some(prior) == receiver {
                grant = serde_json::from_str(&raw)?;
            }
        }
        return Ok(
            json!({"revision":rev,"receiver":receiver,"grant":grant,"bound":bound,"session":name,"endpoint":endpoint,"model":model}),
        );
    }
    let Set {
        session_id,
        project_id,
        baseline,
        receiver,
        grant,
    } = serde_json::from_value(p.clone())?;
    ensure!(
        method == "knowledge/binding/set" && baseline == rev,
        "绑定已变化"
    );
    let grant: Option<Grant> = serde_json::from_value(grant)?;
    if let Some(g) = &grant {
        ensure!(db::receiver(&tx, sid)? == receiver, "端点已变化");
        validate(store, &tx, &project_id, g)?;
    }
    tx.execute(
        "INSERT INTO kn_bindings(session_id,revision,decision,receiver) VALUES(?1,?2,?3,?4)",
        params![
            session_id,
            rev + 1,
            serde_json::to_string(&grant)?,
            if grant.is_some() {
                receiver.as_str()
            } else {
                ""
            }
        ],
    )?;
    history::cut(&tx, sid)?;
    tx.commit()?;
    Ok(json!({"revision":rev+1}))
}

pub(crate) fn revision(store: &Store, sid: &str) -> Result<Option<i64>> {
    let conn = store.conn();
    let rev = db::revision(&conn, sid)?;
    if rev == 0 || db::decision(&conn, sid, rev)?.0 == "null" {
        return Ok(None);
    }
    Ok(Some(rev))
}
#[derive(Clone, Copy)]
pub(crate) struct BindingAtTurn {
    pub revision: i64,
    pub message_id: i64,
}
pub(crate) struct Delivery<'a> {
    pub store: &'a Store,
    pub sid: &'a str,
    pub project: &'a str,
    pub binding: BindingAtTurn,
    pub endpoint: &'a EndpointRow,
    pub window: u32,
}
impl Delivery<'_> {
    /// 每个 HTTP 尝试从未注入的请求重新构造。事务在返回给传输层前释放。
    pub(crate) fn prepare(&self, body: &Value) -> Result<Value> {
        let mut guard = self.store.conn();
        let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !scope::check_worker(&tx, self)? {
            db::check_session(&tx, self.sid, self.project)?;
        }
        ensure!(
            db::revision(&tx, self.sid)? == self.binding.revision,
            "绑定已变化，请重发"
        );
        let (raw, receiver) = db::decision(&tx, self.sid, self.binding.revision)?;
        ensure!(
            receiver == db::receiver(&tx, self.sid)?
                && receiver
                    == db::fingerprint(self.endpoint, body["model"].as_str().context("缺少模型")?)?,
            "接收端已变化，请重新绑定"
        );
        let g: Grant = serde_json::from_str(&raw)?;
        let c = current(self.store, &tx, self.project, &g, None)
            .map_err(|_| anyhow::anyhow!("知识不可用"))?;
        ensure!(
            c.stamp.version == g.stamp.version,
            "知识版本已变化，请重新绑定"
        );
        let (out, ids) = history::assemble(&tx, self, &c, body, &g)?;
        tx.execute(
            "INSERT INTO kn_delivery_attempts(session_id,revision,message_id,version,effective_hash,refs)
             VALUES(?1,?2,?3,?4,?5,?6)",
            params![
                self.sid,
                self.binding.revision,
                self.binding.message_id,
                c.stamp.version,
                c.stamp.effective_hash,
                serde_json::to_string(&ids)?
            ],
        )?;
        tx.commit()?;
        Ok(out)
    }
}
