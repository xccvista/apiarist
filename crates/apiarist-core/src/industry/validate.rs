//! industry：validate。

use anyhow::{anyhow, Result};
use serde_json::{json, Value};

use crate::audit::{self, AuditEvent};
use crate::state::{PackDraftRow, Store};

use super::*;

pub fn contract() -> Value {
    json!({
        "capabilities": KERNEL_CAPABILITIES,
        "groups": DECLARATION_GROUPS,
        "columns": column_contract(),
        "steps": ONBOARDING_STEPS,
        "notice": "声明 ≠ 授权。行业包写下的权限只是『意图』，内核按会话、路径、破坏性与来源逐次裁决并写审计。",
    })
}

/// 有固定列语义的组 → 列标签数组。包作者据此知道每组要写几列、每列是什么。
fn column_contract() -> Value {
    let mut map = serde_json::Map::new();
    for (group, cols) in COLUMN_GROUPS {
        map.insert((*group).to_string(), json!(cols));
    }
    Value::Object(map)
}

pub(crate) const ARRAY_GROUPS: [&str; 11] = [
    "toolgen",
    "entities",
    "lifecycle",
    "flows",
    "checkers",
    "evidence",
    "claims",
    "gates",
    "perms",
    "sources",
    "surfaces",
];

/// 「实体 / 生命周期 / 流程 / 检查器」的每一项必须是数组。
pub(crate) const ITEM_ARRAY_GROUPS: [&str; 4] = ["entities", "lifecycle", "flows", "checkers"];

/// 校验单个行业包声明；返回全部问题，空表示通过。
pub(crate) fn validate_toolgen(entry: &Value, idx: usize, errors: &mut Vec<String>) {
    let Some(obj) = entry.as_object() else {
        errors.push(format!("toolgen[{idx}] 必须是对象"));
        return;
    };
    match obj.get("id").and_then(|v| v.as_str()) {
        None => errors.push(format!("toolgen[{idx}] id 必填且必须是字符串")),
        Some(id) if !valid_slug(id) => errors.push(format!("toolgen[{idx}] id 不合法: {id}")),
        _ => {}
    }
    match obj.get("name").and_then(|v| v.as_str()) {
        None => errors.push(format!("toolgen[{idx}] name 必填且必须是字符串")),
        Some(n) if n.trim().is_empty() => errors.push(format!("toolgen[{idx}] name 不能为空")),
        _ => {}
    }
    match obj.get("command").and_then(|v| v.as_str()) {
        None => errors.push(format!("toolgen[{idx}] command 必填且必须是字符串")),
        Some(c) if c.trim().is_empty() => errors.push(format!("toolgen[{idx}] command 不能为空")),
        _ => {}
    }
    if let Some(v) = obj.get("args") {
        match v.as_array() {
            None => errors.push(format!("toolgen[{idx}] args 必须是字符串数组")),
            Some(items) => {
                if items.iter().any(|i| !i.is_string()) {
                    errors.push(format!("toolgen[{idx}] args 必须是字符串数组"));
                }
            }
        }
    }
    if let Some(v) = obj.get("timeoutMs") {
        match v.as_i64() {
            None => errors.push(format!("toolgen[{idx}] timeoutMs 必须是整数")),
            Some(n) if !(1000..=120000).contains(&n) => errors.push(format!(
                "toolgen[{idx}] timeoutMs 必须在 1000..=120000 之间"
            )),
            _ => {}
        }
    }
    if let Some(v) = obj.get("network") {
        if !v.is_boolean() {
            errors.push(format!("toolgen[{idx}] network 必须是布尔值"));
        }
    }
    if let Some(v) = obj.get("produces") {
        match v.as_str() {
            None => errors.push(format!("toolgen[{idx}] produces 必须是字符串")),
            Some(s) if s != "exit_code" && s != "json" && s != "text" => {
                errors.push(format!("toolgen[{idx}] produces 非法: {s}"))
            }
            _ => {}
        }
    }
}

pub fn toolgen_tools(data: &Value) -> Vec<Value> {
    let Some(items) = data.get("toolgen").and_then(|v| v.as_array()) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let obj = item.as_object()?;
            let mut out = obj.clone();
            if !out.contains_key("args") {
                out.insert("args".into(), json!([]));
            }
            if !out.contains_key("timeoutMs") {
                out.insert("timeoutMs".into(), json!(30000));
            }
            if !out.contains_key("network") {
                out.insert("network".into(), json!(false));
            }
            if !out.contains_key("produces") {
                out.insert("produces".into(), json!("exit_code"));
            }
            Some(Value::Object(out))
        })
        .collect()
}

/// 人工批准检查工具：把 toolgen 里的工具追加到 generatedTools / checkers，写入草稿并写审计。
pub fn approve_toolgen(
    store: &Store,
    pack_id: &str,
    tool_id: &str,
    author: &str,
) -> Result<PackDraftRow> {
    let pack = store
        .get_industry_pack(pack_id)?
        .ok_or_else(|| anyhow!("行业包不存在: {pack_id}"))?;
    anyhow::ensure!(!pack.deleted, "行业包已删除，不能批准: {pack_id}");
    let base = store
        .get_pack_revision(pack_id, pack.rev)?
        .ok_or_else(|| anyhow!("正式修订不存在: {pack_id} rev {}", pack.rev))?;
    let mut data = match store.get_pack_draft(pack_id)? {
        Some(draft) => draft.data,
        None => base.data.clone(),
    };
    let tools = toolgen_tools(&data);
    let tool = tools
        .iter()
        .find(|t| t.get("id").and_then(|v| v.as_str()) == Some(tool_id))
        .ok_or_else(|| anyhow!("检查工具不存在: {tool_id}"))?;
    let name = tool
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(tool_id)
        .to_string();
    let checks = tool
        .get("command")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let next_rev = pack.rev + 1;
    let at = chrono::Utc::now().timestamp_millis();
    {
        let obj = data
            .as_object_mut()
            .ok_or_else(|| anyhow!("草稿数据必须是对象: {pack_id}"))?;
        obj.insert("toolgen".to_string(), Value::Array(tools));
        let generated = obj
            .entry("generatedTools".to_string())
            .or_insert_with(|| json!([]));
        if let Some(arr) = generated.as_array_mut() {
            if !arr
                .iter()
                .any(|g| g.get("name").and_then(Value::as_str) == Some(name.as_str()))
            {
                arr.push(json!({ "name": name, "checks": checks, "rev": next_rev, "at": at }));
            }
        }
        let checkers = obj
            .entry("checkers".to_string())
            .or_insert_with(|| json!([]));
        if let Some(arr) = checkers.as_array_mut() {
            if !arr
                .iter()
                .any(|c| c.get(0).and_then(Value::as_str) == Some(name.as_str()))
            {
                arr.push(json!([name, checks, "生成后", "机械"]));
            }
        }
    }
    let errors = validate(&data);
    anyhow::ensure!(
        errors.is_empty(),
        "检查工具批准后校验失败：{}",
        errors.join("；")
    );
    let changes = diff(&base.data, &data);
    let digest_v = digest(&data);
    let draft = store.upsert_pack_draft(
        pack_id,
        &data,
        &digest_v,
        &changes,
        author,
        Some("检查工具人工批准"),
    )?;
    let mut ev = AuditEvent::new(None, "industry.checker.approved");
    ev.detail = Some(json!({
        "pack_id": pack_id,
        "tool_id": tool_id,
        "tool_name": name,
        "base_rev": draft.base_rev,
        "rev": draft.rev,
        "author": author,
    }));
    audit::record(store, ev);
    Ok(draft)
}
