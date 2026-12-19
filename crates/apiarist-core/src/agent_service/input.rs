//! 工具入参解析：严格拒绝未知字段与非法类型（错误码 `INVALID_ARGUMENT`）。

use super::error::ServiceError;
use serde_json::{Map, Value};

pub(super) fn as_object(value: &Value) -> Result<&Map<String, Value>, ServiceError> {
    value
        .as_object()
        .ok_or_else(|| ServiceError::invalid("参数必须是 JSON 对象"))
}

pub(super) fn deny_extra(map: &Map<String, Value>, allowed: &[&str]) -> Result<(), ServiceError> {
    for key in map.keys() {
        if !allowed.contains(&key.as_str()) {
            return Err(ServiceError::invalid(format!(
                "未知参数: {key}（允许字段: {}）",
                allowed.join(", ")
            )));
        }
    }
    Ok(())
}

pub(super) fn req_str(map: &Map<String, Value>, key: &str) -> Result<String, ServiceError> {
    let raw = map
        .get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| ServiceError::invalid(format!("缺少字符串参数: {key}")))?;
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ServiceError::invalid(format!("参数不能为空: {key}")));
    }
    if trimmed.len() > 16_384 {
        return Err(ServiceError::invalid(format!("参数过长: {key}")));
    }
    Ok(trimmed.to_string())
}

/// 幂等键 requestId：非空且不超过 128 字符（与工具 Schema 的 maxLength 一致）。
pub(super) fn req_request_id(map: &Map<String, Value>) -> Result<String, ServiceError> {
    let id = req_str(map, "requestId")?;
    if id.chars().count() > 128 {
        return Err(ServiceError::invalid("requestId 最多 128 字符"));
    }
    Ok(id)
}

pub(super) fn opt_str(map: &Map<String, Value>, key: &str) -> Result<Option<String>, ServiceError> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                Err(ServiceError::invalid(format!("参数不能为空: {key}")))
            } else {
                Ok(Some(trimmed.to_string()))
            }
        }
        Some(_) => Err(ServiceError::invalid(format!("参数类型应为字符串: {key}"))),
    }
}

pub(super) fn opt_bool(
    map: &Map<String, Value>,
    key: &str,
    default: bool,
) -> Result<bool, ServiceError> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err(ServiceError::invalid(format!("参数类型应为布尔值: {key}"))),
    }
}

pub(super) fn opt_u64(map: &Map<String, Value>, key: &str) -> Result<Option<u64>, ServiceError> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or_else(|| ServiceError::invalid(format!("参数应为非负整数: {key}"))),
    }
}

pub(super) fn opt_i64(map: &Map<String, Value>, key: &str) -> Result<Option<i64>, ServiceError> {
    match map.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_i64()
            .map(Some)
            .ok_or_else(|| ServiceError::invalid(format!("参数应为整数: {key}"))),
    }
}

pub(super) fn req_array<'a>(
    map: &'a Map<String, Value>,
    key: &str,
) -> Result<&'a Vec<Value>, ServiceError> {
    map.get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| ServiceError::invalid(format!("缺少数组参数: {key}")))
}
