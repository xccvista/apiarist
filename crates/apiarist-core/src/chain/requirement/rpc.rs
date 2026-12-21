//! 需求聚合的 RPC 适配：`chain/requirement/*`（serde 严格入参，拒绝未知字段）。

use anyhow::{anyhow, bail, Result};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::state::Store;

use super::{DecideInput, ReviseInput};

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CreateParams {
    project_id: String,
    title: String,
    #[serde(default)]
    goal: Option<String>,
    #[serde(default)]
    acceptance: Option<String>,
    #[serde(default)]
    upstream_id: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ListParams {
    project_id: String,
    #[serde(default)]
    status: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct GetParams {
    requirement_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct DecideParams {
    requirement_id: String,
    decision: String,
    expected_revision: i64,
    expected_round: i64,
    channel: String,
    #[serde(default)]
    note: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ReviseParams {
    requirement_id: String,
    mode: String,
    expected_revision: i64,
    expected_round: i64,
    channel: String,
    #[serde(default)]
    goal: Option<String>,
    #[serde(default)]
    acceptance: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

fn parse<T: serde::de::DeserializeOwned>(params: &Value) -> Result<T> {
    serde_json::from_value(params.clone()).map_err(|e| anyhow!("参数错误：{e}"))
}

pub fn call(store: &Store, method: &str, params: &Value) -> Result<Value> {
    match method {
        "chain/requirement/create" => {
            let p: CreateParams = parse(params)?;
            let requirement = super::create(
                store,
                &p.project_id,
                &p.title,
                p.goal.as_deref(),
                p.acceptance.as_deref(),
                p.upstream_id.as_deref(),
            )?;
            Ok(json!({ "requirement": requirement }))
        }
        "chain/requirement/list" => {
            let p: ListParams = parse(params)?;
            let requirements = super::list(store, &p.project_id, p.status.as_deref())?;
            Ok(json!({ "projectId": p.project_id, "requirements": requirements }))
        }
        "chain/requirement/get" => {
            let p: GetParams = parse(params)?;
            let detail = super::get(store, &p.requirement_id)?;
            Ok(serde_json::to_value(detail)?)
        }
        "chain/requirement/decide" => {
            let p: DecideParams = parse(params)?;
            let (requirement, decision_row) = super::decide(
                store,
                &DecideInput {
                    requirement_id: &p.requirement_id,
                    decision: &p.decision,
                    expected_revision: p.expected_revision,
                    expected_round: p.expected_round,
                    channel: &p.channel,
                    note: p.note.as_deref(),
                },
            )?;
            Ok(json!({ "requirement": requirement, "decision": decision_row }))
        }
        "chain/requirement/revise" => {
            let p: ReviseParams = parse(params)?;
            let (requirement, revision, round) = super::revise(
                store,
                &ReviseInput {
                    requirement_id: &p.requirement_id,
                    mode: &p.mode,
                    expected_revision: p.expected_revision,
                    expected_round: p.expected_round,
                    channel: &p.channel,
                    goal: p.goal.as_deref(),
                    acceptance: p.acceptance.as_deref(),
                    note: p.note.as_deref(),
                },
            )?;
            Ok(json!({
                "requirement": requirement,
                "revision": revision,
                "round": round,
            }))
        }
        _ => bail!("未知需求方法: {method}"),
    }
}
