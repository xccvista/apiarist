//! `ask` 嵌套对象的字段白名单：拒绝内核不识别的字段，避免静默透传或拼写错误。

use super::error::ServiceError;
use super::input::deny_extra;
use serde_json::{Map, Value};

const ASK_KEYS: &[&str] = &[
    "question",
    "options",
    "multi",
    "default_choice",
    "human_timeout_ms",
    "branches",
];

const BRANCH_TASK_KEYS: &[&str] = &["title", "kind", "command", "model"];

pub(super) fn validate_human_ask(ask: Option<&Value>, index: usize) -> Result<(), ServiceError> {
    let value = ask.ok_or_else(|| ServiceError::invalid("human 任务需要对象类型的 ask"))?;
    validate_ask_shape(value, index)
}

fn validate_ask_shape(ask: &Value, index: usize) -> Result<(), ServiceError> {
    let obj = ask
        .as_object()
        .ok_or_else(|| ServiceError::invalid(format!("tasks[{index}].ask 必须是对象")))?;
    check_keys(obj, ASK_KEYS, &format!("tasks[{index}].ask"))?;
    let Some(branches) = obj.get("branches").and_then(Value::as_object) else {
        return Ok(());
    };
    for (option, tasks) in branches {
        let Some(items) = tasks.as_array() else {
            continue;
        };
        for (pos, item) in items.iter().enumerate() {
            let Some(branch) = item.as_object() else {
                continue;
            };
            check_keys(
                branch,
                BRANCH_TASK_KEYS,
                &format!("tasks[{index}].ask.branches[{option}][{pos}]"),
            )?;
        }
    }
    Ok(())
}

fn check_keys(map: &Map<String, Value>, allowed: &[&str], path: &str) -> Result<(), ServiceError> {
    deny_extra(map, allowed)
        .map_err(|err| ServiceError::invalid(format!("{path} 非法: {}", err.message)))
}
