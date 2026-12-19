//! 本机用户手动标记的需求来源。提议与正式需求链、知识裁决分离。
use crate::state::{sha256_hex, Store};
use anyhow::{bail, ensure, Context, Result};
use rusqlite::{params, Connection, OptionalExtension, TransactionBehavior};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
mod read;
#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct List {
    project_id: String,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Write<T> {
    project_id: String,
    key: String,
    request: T,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Mark {
    session_id: String,
    message_id: i64,
    hash: String,
    start: i64,
    end: i64,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Decision {
    id: String,
    revision: i64,
    action: Action,
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
enum Action {
    Ignore,
    Restore,
    Remove,
    Associate {
        #[serde(rename = "requirementId")]
        requirement: String,
        #[serde(rename = "specRevisionId")]
        spec_rev: String,
    },
}

pub(crate) fn call(store: &Store, method: &str, input: &Value) -> Result<Value> {
    let mut guard = store.conn();
    let tx = guard.transaction_with_behavior(if method == "chain/source/list" {
        TransactionBehavior::Deferred
    } else {
        TransactionBehavior::Immediate
    })?;
    let result = match method {
        "chain/source/list" => {
            let list: List = serde_json::from_value(input.clone()).context("来源查询参数无效")?;
            active(&tx, &list.project_id)?;
            read::list(&tx, &list.project_id)?
        }
        "chain/source/mark" => write::<Mark>(&tx, input)?,
        "chain/source/decide" => write::<Decision>(&tx, input)?,
        _ => bail!("未知来源操作"),
    };
    tx.commit()?;
    Ok(result)
}
fn active(db: &Connection, project: &str) -> Result<()> {
    db.query_row(
        "SELECT 1 FROM projects WHERE id=?1 AND status='active'",
        [project],
        |_| Ok(()),
    )
    .context("项目不可用")
}
trait Change: Serialize + serde::de::DeserializeOwned {
    fn apply(&self, db: &Connection, project: &str) -> Result<(String, i64)>;
}
fn write<T: Change>(db: &Connection, input: &Value) -> Result<Value> {
    let Write {
        project_id: project,
        key,
        request,
    } = serde_json::from_value::<Write<T>>(input.clone()).context("来源操作参数无效")?;
    active(db, &project)?;
    ensure!(!key.trim().is_empty(), "缺少操作标识");
    let digest = sha256_hex(&serde_json::to_vec(&request)?);
    let prior = db
        .query_row(
            "SELECT payload,source,revision FROM requirement_source_ops WHERE project=?1 AND op=?2",
            params![project, key],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            },
        )
        .optional()?;
    let (id, revision) = if let Some((payload, id, revision)) = prior {
        read::one(db, &project, &id)?;
        ensure!(payload == digest, "操作标识已用于其他请求");
        (id, revision)
    } else {
        let (id, revision) = request.apply(db, &project)?;
        db.execute(
            "INSERT INTO requirement_source_ops(project,op,payload,source,revision)
             VALUES(?1,?2,?3,?4,?5)",
            params![project, key, digest, id, revision],
        )?;
        (id, revision)
    };
    Ok(json!({"id":id,"revision":revision}))
}
impl Change for Mark {
    fn apply(&self, db: &Connection, project: &str) -> Result<(String, i64)> {
        let (body, rev): (String, i64) = db
            .query_row(
                "SELECT m.content,m.revision FROM messages m JOIN sessions s ON m.session_id=s.id
            WHERE s.project_id=?1 AND s.kind='main' AND s.id=?2 AND m.id=?3
            AND m.role='user' AND m.kind='text'",
                params![project, self.session_id, self.message_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .context("用户原话不可用")?;
        ensure!(
            read::excerpt(&body, &self.hash, self.start, self.end).is_some(),
            "来源修订或片段范围无效"
        );
        let id = uuid::Uuid::new_v4().to_string();
        db.execute(
            "INSERT INTO requirement_sources(project,session,message,msg_rev,digest,start,end,id)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
            ON CONFLICT(project,session,message,msg_rev,digest,start,end) DO NOTHING",
            params![
                project,
                self.session_id,
                self.message_id,
                rev,
                self.hash,
                self.start,
                self.end,
                id
            ],
        )?;
        Ok(db.query_row(
            "SELECT id,revision FROM requirement_sources WHERE project=?1 AND session=?2
             AND message=?3 AND msg_rev=?4 AND digest=?5 AND start=?6 AND end=?7",
            params![
                project,
                self.session_id,
                self.message_id,
                rev,
                self.hash,
                self.start,
                self.end
            ],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?)
    }
}
impl Change for Decision {
    fn apply(&self, db: &Connection, project: &str) -> Result<(String, i64)> {
        let item = read::one(db, project, &self.id)?;
        ensure!(item.revision == self.revision, "来源基线已变化，请重新读取");
        let (state, req, rev) = match (&self.action, item.state.as_str()) {
            (Action::Ignore, "pending") => ("ignored", None, None),
            (Action::Restore, "ignored") | (Action::Remove, "proposed" | "stale") => {
                ("pending", None, None)
            }
            (
                Action::Associate {
                    requirement,
                    spec_rev,
                },
                "pending",
            ) => {
                ensure!(
                    read::current(db, project, requirement, spec_rev)?,
                    "需求不可用或修订已变化"
                );
                ("proposed", Some(requirement), Some(spec_rev))
            }
            _ => bail!("当前来源状态不允许此操作"),
        };
        let n = db.execute(
            "UPDATE requirement_sources SET state=?1,requirement=?2,spec_rev=?3,
             revision=revision+1 WHERE project=?4 AND id=?5 AND revision=?6",
            params![state, req, rev, project, self.id, self.revision],
        )?;
        ensure!(n == 1, "来源已变化");
        Ok((self.id.clone(), self.revision + 1))
    }
}
