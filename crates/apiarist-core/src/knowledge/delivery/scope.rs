//! 用户按编排授权，任务只能减少句子。每个执行会话固定一次授权和任务代次。
use super::*;
use crate::state::TaskRow;
use std::collections::BTreeMap;
type Limits = BTreeMap<String, BTreeSet<String>>;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Decision {
    project_id: String,
    scope_id: String,
    baseline: i64,
    receiver: String,
    endpoint_id: String,
    model: String,
    grant: Value,
    #[serde(default)]
    task_sentences: Limits,
}
fn revision(conn: &Connection, id: &str) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(MAX(revision),0) FROM kn_scope_grants WHERE scope_id=?1",
        [id],
        |r| r.get(0),
    )?)
}
pub(crate) fn protected(store: &Store, id: &str) -> Result<bool> {
    Ok(revision(&store.conn(), id)? > 0)
}
fn receiver(conn: &Connection, id: &str, model: &str) -> Result<String> {
    ensure!(!model.trim().is_empty(), "缺少模型");
    let data = conn.query_row(
        "SELECT id,base_url,api_kind,api_key_ref,created_at FROM model_endpoints WHERE id=?1",
        [id],
        |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, String>(4)?,
                model,
            ))
        },
    )?;
    Ok(crate::state::sha256_hex(&serde_json::to_vec(&data)?))
}
pub(crate) fn call(store: &Store, method: &str, p: &Value) -> Result<Value> {
    let project = p["projectId"].as_str().context("缺少项目")?;
    let id = p["scopeId"].as_str().context("缺少编排")?;
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    tx.query_row("SELECT 1 FROM scopes s JOIN projects p ON p.id=s.project_id WHERE s.id=?1 AND p.id=?2 AND p.status='active'",[id,project],|_|Ok(()))?;
    let rev = revision(&tx, id)?;
    if method == "knowledge/scope/get" {
        let fp = receiver(
            &tx,
            p["endpointId"].as_str().context("缺少端点")?,
            p["model"].as_str().context("缺少模型")?,
        )?;
        let mut result = json!({"revision":rev,"receiver":fp,"bound":false,"grant":null});
        if rev > 0 {
            let (prior, raw, limits) = decision(&tx, id, rev)?;
            result["bound"] = json!(raw != "null");
            if prior == fp {
                result["grant"] = serde_json::from_str(&raw)?;
                result["taskSentences"] = serde_json::from_str(&limits)?;
            }
        }
        return Ok(result);
    }
    let d: Decision = serde_json::from_value(p.clone())?;
    ensure!(
        method == "knowledge/scope/set"
            && rev == d.baseline
            && d.project_id == project
            && d.scope_id == id,
        "授权已变化"
    );
    let grant: Option<Grant> = serde_json::from_value(d.grant)?;
    if let Some(g) = &grant {
        ensure!(
            receiver(&tx, &d.endpoint_id, &d.model)? == d.receiver,
            "端点已变化"
        );
        validate(store, &tx, project, g)?;
        for (task, ids) in &d.task_sentences {
            ensure!(ids.is_subset(&g.sentences), "超出编排授权");
            tx.query_row(
                "SELECT 1 FROM tasks WHERE id=?1 AND scope_id=?2 AND project_id=?3 AND kind='llm'",
                [task, id, project],
                |_| Ok(()),
            )?;
        }
    } else {
        ensure!(d.task_sentences.is_empty(), "解除时不能附带任务授权");
    }
    tx.execute("INSERT INTO kn_scope_grants(scope_id,revision,receiver,decision,limits_json) VALUES(?1,?2,?3,?4,?5)",
 params![id,rev+1,d.receiver,serde_json::to_string(&grant)?,serde_json::to_string(&d.task_sentences)?])?;
    tx.commit()?;
    Ok(json!({"revision":rev+1}))
}
fn decision(conn: &Connection, id: &str, rev: i64) -> Result<(String, String, String)> {
    Ok(conn.query_row("SELECT receiver,decision,limits_json FROM kn_scope_grants WHERE scope_id=?1 AND revision=?2",params![id,rev],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?)
}
/// None 表示从未绑定，Some(0) 表示已解除但不得回灌曾经的账本。
pub(crate) fn inherit(
    store: &Store,
    task: &TaskRow,
    sid: &str,
    ep: &EndpointRow,
    model: &str,
) -> Result<Option<i64>> {
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let rev = revision(&tx, &task.scope_id)?;
    if rev == 0 {
        return Ok(None);
    }
    let (fp, raw, limits) = decision(&tx, &task.scope_id, rev)?;
    tx.execute(
        "INSERT INTO kn_worker_grants(session_id,task_id,epoch,scope_id,revision)
         VALUES(?1,?2,?3,?4,?5)",
        params![sid, task.id, task.epoch, task.scope_id, rev],
    )?;
    if raw == "null" {
        tx.commit()?;
        return Ok(Some(0));
    }
    ensure!(
        receiver(&tx, &ep.id, model)? == fp && db::fingerprint(ep, model)? == fp,
        "编排接收端未获授权"
    );
    let mut g: Grant = serde_json::from_str(&raw)?;
    if let Some(ids) = serde_json::from_str::<Limits>(&limits)?.remove(&task.id) {
        g.sentences = g.sentences.intersection(&ids).cloned().collect();
    }
    ensure!(tx.execute("UPDATE sessions SET provider_ref=?1,model=?2 WHERE id=?3 AND project_id=?4 AND kind='worker' AND status='active'",params![ep.id,model,sid,task.project_id])?==1,"执行会话不可用");
    tx.execute(
        "INSERT INTO kn_bindings(session_id,revision,decision,receiver) VALUES(?1,?2,?3,?4)",
        params![sid, rev, serde_json::to_string(&g)?, fp],
    )?;
    tx.commit()?;
    Ok(Some(rev))
}
pub(super) fn check_worker(conn: &Connection, d: &Delivery<'_>) -> Result<bool> {
    let worker: bool = conn.query_row(
        "SELECT kind='worker' FROM sessions WHERE id=?1",
        [d.sid],
        |r| r.get(0),
    )?;
    if worker {
        let (id, rev): (String, i64) = conn.query_row(
            "SELECT w.scope_id,w.revision FROM kn_worker_grants w
 JOIN tasks t ON t.id=w.task_id AND t.epoch=w.epoch AND t.scope_id=w.scope_id
 JOIN scopes s ON s.id=w.scope_id AND s.project_id=t.project_id
 JOIN projects p ON p.id=s.project_id JOIN sessions u ON u.id=w.session_id AND u.project_id=p.id
 WHERE w.session_id=?1 AND p.id=?2 AND p.status='active' AND u.status='active'
 AND t.status='running' AND t.kind='llm' AND s.status IN ('running','paused') AND t.lease_until>?3",
            params![d.sid, d.project, chrono::Utc::now().timestamp_millis()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(
            rev == d.binding.revision && rev == revision(conn, &id)?,
            "编排授权已变化"
        );
    }
    Ok(worker)
}

/// 核对器收到的产物可能复述知识。不得把旧尝试交给其他接收端或新授权。
pub(crate) struct Review<'a> {
    pub store: &'a Store,
    pub task: &'a TaskRow,
    pub endpoint: &'a EndpointRow,
}
impl crate::provider::RequestCheck for Review<'_> {
    fn prepare(&self, body: &Value) -> Result<Value> {
        let mut guard = self.store.conn();
        let tx = guard.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let t = self.task;
        let rev = revision(&tx, &t.scope_id)?;
        let (fp, raw, _) = decision(&tx, &t.scope_id, rev)?;
        let (sid, assigned): (String, i64) = tx.query_row(
            "SELECT w.session_id,w.revision FROM kn_worker_grants w
             JOIN tasks t ON t.id=w.task_id AND t.scope_id=w.scope_id AND t.epoch=w.epoch
             JOIN scopes s ON s.id=w.scope_id AND s.project_id=t.project_id
             JOIN projects p ON p.id=t.project_id
             WHERE w.task_id=?1 AND w.scope_id=?2 AND w.epoch=?3 AND t.status='verifying'
             AND t.project_id=?4 AND p.status='active' AND s.status IN ('running','paused')
             GROUP BY w.task_id HAVING COUNT(*)=1",
            params![t.id, t.scope_id, t.epoch, t.project_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        ensure!(assigned == rev, "核对授权已变化");
        if raw == "null" {
            return Ok(body.clone());
        }
        let model = body["model"].as_str().context("缺少模型")?;
        ensure!(
            db::revision(&tx, &sid)? == rev
                && fp == db::fingerprint(self.endpoint, model)?
                && fp == receiver(&tx, &self.endpoint.id, model)?,
            "核对授权已变化"
        );
        let g: Grant = serde_json::from_str(&raw)?;
        let c = current(self.store, &tx, &t.project_id, &g, None)?;
        let valid:bool=tx.query_row("SELECT COUNT(*)>0 AND MIN(version=?2 AND effective_hash=?3) FROM kn_delivery_attempts WHERE session_id=?1",params![sid,c.stamp.version,c.stamp.effective_hash],|r|r.get(0))?;
        ensure!(valid, "核对依据已变化");
        Ok(body.clone())
    }
}
