//! 项目角色目录的 RPC 适配：`orchestration/roles/*`（旧 `get` / `set` 由 dispatch 另接）。

use anyhow::{bail, Result};
use serde_json::{json, Value};

use crate::state::Store;

pub fn call(store: &Store, method: &str, params: &Value) -> Result<Value> {
    match method {
        "orchestration/roles/list" => {
            let project_id = require_str(params, "projectId")?;
            let roles = super::list(store, project_id)?;
            Ok(json!({ "projectId": project_id, "roles": roles }))
        }
        "orchestration/roles/create" => {
            let project_id = require_str(params, "projectId")?;
            let name = require_str(params, "name")?;
            let prompt = require_str(params, "prompt")?;
            let model = optional_str(params, "model")?;
            let role = super::create(store, project_id, name, model, prompt)?;
            Ok(json!({ "role": role }))
        }
        "orchestration/roles/copy" => {
            let project_id = require_str(params, "projectId")?;
            let role_id = require_str(params, "roleId")?;
            let name = require_str(params, "name")?;
            let role = super::copy(store, project_id, role_id, name)?;
            Ok(json!({ "role": role }))
        }
        "orchestration/roles/update" => {
            let project_id = require_str(params, "projectId")?;
            let role_id = require_str(params, "roleId")?;
            let name = require_str(params, "name")?;
            let model = require_str(params, "model")?;
            let prompt = require_str(params, "prompt")?;
            let expected_revision = require_i64(params, "expectedRevision")?;
            let role = super::update(
                store,
                project_id,
                role_id,
                name,
                model,
                prompt,
                expected_revision,
            )?;
            Ok(json!({ "role": role }))
        }
        "orchestration/roles/disable" => {
            let project_id = require_str(params, "projectId")?;
            let role_id = require_str(params, "roleId")?;
            let role = super::disable(store, project_id, role_id)?;
            Ok(json!({ "role": role }))
        }
        "orchestration/roles/enable" => {
            let project_id = require_str(params, "projectId")?;
            let role_id = require_str(params, "roleId")?;
            let role = super::enable(store, project_id, role_id)?;
            Ok(json!({ "role": role }))
        }
        _ => bail!("未知角色方法: {method}"),
    }
}

fn require_str<'a>(params: &'a Value, key: &str) -> Result<&'a str> {
    match params.get(key) {
        Some(Value::String(s)) => Ok(s.as_str()),
        Some(_) => bail!("参数 {key} 必须是字符串"),
        None => bail!("缺少参数 {key}"),
    }
}

fn optional_str<'a>(params: &'a Value, key: &str) -> Result<Option<&'a str>> {
    match params.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.as_str())),
        Some(_) => bail!("参数 {key} 必须是字符串"),
    }
}

fn require_i64(params: &Value, key: &str) -> Result<i64> {
    match params.get(key) {
        Some(v) => v
            .as_i64()
            .ok_or_else(|| anyhow::anyhow!("参数 {key} 必须是整数")),
        None => bail!("缺少参数 {key}"),
    }
}
