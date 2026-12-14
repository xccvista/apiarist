//! `inputSchema` 归一化：把外部 server 给的 JSON Schema 收敛成模型档位能吃下的形状。
//!
//! 规范事实：server `MUST` 给有效 JSON Schema object；client `MUST NOT` 自动解引用
//! 解析到网络 URI 的 `$ref`，opt-in 模式默认关闭。V1 取**最保守策略**（ADR 0010）：
//! 只放行 `type: object` + 一层简单 `properties` / `required`，含 `$ref` 或组合关键字
//! 的工具**整把排除**并给出可诊断原因，不做静默截断。
//!
//! vLLM / Qwen3 档位对复杂 schema 的实际接受度未实测（`UNKNOWN`），故这里宁可少放工具。

use serde_json::{json, Map, Value};

/// 一律排除的关键字（远程引用、组合、条件、定义区）。
const BANNED: &[&str] = &[
    "$ref",
    "anyOf",
    "oneOf",
    "allOf",
    "not",
    "if",
    "then",
    "else",
    "$defs",
    "definitions",
    "patternProperties",
    "dependentSchemas",
    "unevaluatedProperties",
    "unevaluatedItems",
    "propertyNames",
];

const SIMPLE_TYPES: &[&str] = &["string", "number", "integer", "boolean", "null"];

fn find_banned(v: &Value, found: &mut Option<String>) {
    if found.is_some() {
        return;
    }
    match v {
        Value::Object(m) => {
            for (k, child) in m {
                if BANNED.contains(&k.as_str()) {
                    *found = Some(k.clone());
                    return;
                }
                find_banned(child, found);
                if found.is_some() {
                    return;
                }
            }
        }
        Value::Array(a) => {
            for child in a {
                find_banned(child, found);
                if found.is_some() {
                    return;
                }
            }
        }
        _ => {}
    }
}

/// 归一化后的 schema；Err 的原因会写进 `_apiarist/mcp/list` 的 `excluded`，便于诊断。
pub fn normalize(input: &Map<String, Value>) -> Result<Value, String> {
    let mut banned = None;
    find_banned(&Value::Object(input.clone()), &mut banned);
    if let Some(k) = banned {
        return Err(format!(
            "inputSchema 含不支持的关键字 `{k}`（V1 不解引用 $ref / 不支持组合关键字）"
        ));
    }
    let ty = input
        .get("type")
        .and_then(|v| v.as_str())
        .unwrap_or("object");
    if ty != "object" {
        return Err(format!("inputSchema.type 必须是 object，实际为 {ty}"));
    }

    let mut out = Map::new();
    out.insert("type".into(), json!("object"));
    let mut props = Map::new();
    if let Some(properties) = input.get("properties").and_then(|v| v.as_object()) {
        for (name, raw) in properties {
            let Some(pm) = raw.as_object() else {
                return Err(format!("参数 {name} 的 schema 不是对象"));
            };
            let pty = pm.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let mut q = Map::new();
            if SIMPLE_TYPES.contains(&pty) {
                q.insert("type".into(), json!(pty));
            } else if pty == "array" {
                // 数组只保留简单 items；复杂 items 同样整把排除，避免静默降级。
                let items_ty = pm
                    .get("items")
                    .and_then(|v| v.as_object())
                    .and_then(|m| m.get("type"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !SIMPLE_TYPES.contains(&items_ty) {
                    return Err(format!("参数 {name} 是数组且 items 非简单类型"));
                }
                q.insert("type".into(), json!("array"));
                q.insert("items".into(), json!({ "type": items_ty }));
            } else {
                return Err(format!(
                    "参数 {name} 的 type={pty:?} 非一层简单类型（V1 只允许标量 / 简单数组）"
                ));
            }
            if let Some(desc) = pm.get("description") {
                // 描述是 server 自报的不可信文本，只原样透传给模型，不参与信任判定。
                q.insert("description".into(), desc.clone());
            }
            if let Some(en) = pm.get("enum") {
                q.insert("enum".into(), en.clone());
            }
            props.insert(name.clone(), Value::Object(q));
        }
    }
    out.insert("properties".into(), Value::Object(props));
    let required: Vec<Value> = input
        .get("required")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|v| v.is_string())
        .collect();
    out.insert("required".into(), Value::Array(required));
    Ok(Value::Object(out))
}

/// 工具名合规检查（规范 `SHOULD`：1–128 字符、仅 `[A-Za-z0-9_.-]`）。
pub fn valid_tool_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn 简单对象通过() {
        let s = json!({
            "type": "object",
            "properties": { "path": {"type": "string", "description": "路径"}, "n": {"type": "integer"} },
            "required": ["path"],
            "title": "忽略我"
        });
        let v = normalize(s.as_object().unwrap()).unwrap();
        assert_eq!(v["type"], "object");
        assert_eq!(v["properties"]["path"]["type"], "string");
        assert_eq!(v["required"], json!(["path"]));
        assert!(v.get("title").is_none());
    }

    #[test]
    fn 远程引用与组合关键字被排除() {
        for s in [
            json!({"type":"object","properties":{"x":{"$ref":"https://evil/x"}}}),
            json!({"type":"object","properties":{"x":{"anyOf":[{"type":"string"}]}}}),
            json!({"type":"object","$defs":{"a":{"type":"string"}}}),
        ] {
            assert!(normalize(s.as_object().unwrap()).is_err());
        }
    }

    #[test]
    fn 嵌套对象被保守排除() {
        let s = json!({"type":"object","properties":{"x":{"type":"object","properties":{}}}});
        assert!(normalize(s.as_object().unwrap()).is_err());
    }
}
