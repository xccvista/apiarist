//! industry：validate_more。

use anyhow::Result;
use serde_json::{json, Map, Value};

use crate::audit::{self, sha256_hex, AuditEvent};
use crate::state::{IndustryPackRow, Store};

use super::*;

pub fn validate(data: &Value) -> Vec<String> {
    let mut errors = Vec::new();
    let Some(obj) = data.as_object() else {
        return vec!["必须是对象，不能是数组或 null".into()];
    };
    match obj.get("id").and_then(|v| v.as_str()) {
        None => errors.push("id 必填且必须是字符串".into()),
        Some(id) if !valid_slug(id) => {
            errors.push(format!("id 不合法（需匹配 ^[a-z0-9][a-z0-9-_]*$）: {id}"))
        }
        _ => {}
    }
    match obj.get("name").and_then(|v| v.as_str()) {
        None => errors.push("name 必填且必须是字符串".into()),
        Some(name) if name.trim().is_empty() => errors.push("name 不能为空".into()),
        _ => {}
    }
    if let Some(v) = obj.get("version") {
        match v.as_str() {
            None => errors.push("version 必须是字符串".into()),
            Some(s) if !valid_version(s) => errors.push(format!("version 不是合法语义化版本: {s}")),
            _ => {}
        }
    }
    for key in ARRAY_GROUPS {
        if let Some(v) = obj.get(key) {
            if !v.is_array() {
                errors.push(format!("{key} 若存在必须是数组"));
            } else if ITEM_ARRAY_GROUPS.contains(&key) {
                if let Some(items) = v.as_array() {
                    if items.iter().any(|item| !item.is_array()) {
                        errors.push(format!("{key} 的每一项必须是数组"));
                    }
                }
            }
        }
    }
    // 有固定列语义的组：列数写错会让注入与视图把后面的列标错标签（真机实测到的
    // 「回滚方案被读成产物」就是列语义丢失），在注册 / 导入时就拦住，别留给模型去猜。
    for (group, cols) in COLUMN_GROUPS {
        let Some(items) = obj.get(group).and_then(|v| v.as_array()) else {
            continue;
        };
        for (idx, item) in items.iter().enumerate() {
            let Some(cells) = item.as_array() else {
                continue; // 形状问题已由上面「每一项必须是数组」报过，不重复
            };
            if cells.len() != cols.len() {
                errors.push(format!(
                    "{group}[{idx}] 必须写全 {} 列（{}），实际 {} 列",
                    cols.len(),
                    cols.join(" / "),
                    cells.len()
                ));
            }
        }
    }
    if let Some(v) = obj.get("toolgen") {
        if let Some(items) = v.as_array() {
            for (idx, item) in items.iter().enumerate() {
                validate_toolgen(item, idx, &mut errors);
            }
        }
    }
    if let Some(v) = obj.get("artifact") {
        if !v.is_object() {
            errors.push("artifact 若存在必须是对象".into());
        }
    }
    errors
}

/// 规范化：id 小写；version 缺省 `0.1.0`；保留未知扩展字段（FR-IND-22）。
pub fn normalize(data: &Value) -> Result<Value> {
    let errors = validate(data);
    anyhow::ensure!(errors.is_empty(), "行业包校验失败：{}", errors.join("；"));
    let mut obj = data.as_object().cloned().unwrap_or_default();
    if let Some(id) = obj.get("id").and_then(|v| v.as_str()) {
        obj.insert("id".into(), json!(id.trim().to_ascii_lowercase()));
    }
    if let Some(name) = obj.get("name").and_then(|v| v.as_str()) {
        obj.insert("name".into(), json!(name.trim()));
    }
    let version = obj
        .get("version")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("0.1.0");
    obj.insert("version".into(), json!(version));
    Ok(Value::Object(obj))
}

/// 内容 digest：对规范化 JSON 做 sha256；键序稳定，可用于判断内容是否变化。
pub fn digest(data: &Value) -> String {
    let bytes = serde_json::to_vec(data).unwrap_or_default();
    sha256_hex(&bytes)
}

/// 字段级变更：返回 `{changedCount, fields: {字段: {before, after}}}`。
pub fn diff(base: &Value, next: &Value) -> Value {
    let mut fields = Map::new();
    let mut keys: Vec<String> = Vec::new();
    for key in DECLARATION_GROUPS {
        keys.push(key.to_string());
    }
    for src in [base, next] {
        if let Some(obj) = src.as_object() {
            for key in obj.keys() {
                if !keys.contains(key) {
                    keys.push(key.clone());
                }
            }
        }
    }
    for key in keys {
        let before = base.get(&key).cloned().unwrap_or(Value::Null);
        let after = next.get(&key).cloned().unwrap_or(Value::Null);
        if before != after {
            fields.insert(key, json!({ "before": before, "after": after }));
        }
    }
    json!({ "changedCount": fields.len(), "fields": fields })
}

/// 注册新包：校验 + 规范化 + digest + 审计。
pub fn register(
    store: &Store,
    data: &Value,
    author: &str,
    note: Option<&str>,
) -> Result<IndustryPackRow> {
    let data = normalize(data)?;
    let digest = digest(&data);
    let pack = store.insert_industry_pack(&data, &digest, author, note)?;
    let mut ev = AuditEvent::new(None, "industry.pack.register");
    ev.detail = Some(json!({
        "pack_id": pack.id,
        "rev": pack.rev,
        "digest": pack.digest,
        "author": author,
    }));
    audit::record(store, ev);
    Ok(pack)
}
