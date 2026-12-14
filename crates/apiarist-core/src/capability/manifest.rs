//! capability：manifest。

use anyhow::{Context, Result};
use serde_json::{Map, Value};

use super::*;

pub fn validate_manifest(kind: &str, manifest: &Value) -> Result<()> {
    anyhow::ensure!(manifest.is_object(), "manifest 必须是对象");
    if kind != "plugin" {
        return Ok(());
    }
    if let Some(commands) = manifest.get("commands") {
        let arr = commands
            .as_array()
            .context("manifest.commands 必须是数组")?;
        for (i, item) in arr.iter().enumerate() {
            let obj = item
                .as_object()
                .with_context(|| format!("manifest.commands[{i}] 必须是对象"))?;
            let slug = obj.get("slug").and_then(Value::as_str).unwrap_or("");
            anyhow::ensure!(
                is_slug(slug),
                "manifest.commands[{i}].slug 不合法（需匹配 ^[a-z0-9][a-z0-9-_]*$）"
            );
            let title = obj.get("title").and_then(Value::as_str).unwrap_or("");
            anyhow::ensure!(
                !title.trim().is_empty(),
                "manifest.commands[{i}].title 不能为空"
            );
            if let Some(risk) = obj.get("risk").and_then(Value::as_str) {
                anyhow::ensure!(
                    matches!(risk, "low" | "medium" | "high"),
                    "manifest.commands[{i}].risk 只能是 low / medium / high"
                );
            }
            if let Err(e) = parse_command_prompt(obj) {
                anyhow::bail!("manifest.commands[{i}] 的 prompt 声明不合法：{e}");
            }
            if let Err(e) = parse_command_effect(obj) {
                anyhow::bail!("manifest.commands[{i}] 的 effect 声明不合法：{e}");
            }
        }
    }
    if let Some(views) = manifest.get("views") {
        let arr = views.as_array().context("manifest.views 必须是数组")?;
        for (i, item) in arr.iter().enumerate() {
            let obj = item
                .as_object()
                .with_context(|| format!("manifest.views[{i}] 必须是对象"))?;
            let slot = obj.get("slot").and_then(Value::as_str).unwrap_or("");
            anyhow::ensure!(
                VIEW_SLOTS.contains(&slot),
                "manifest.views[{i}].slot 不在稳定插槽内：{slot}（可用：{}）",
                VIEW_SLOTS.join(" / ")
            );
            let view = obj.get("view").and_then(Value::as_str).unwrap_or("");
            anyhow::ensure!(
                is_slug(view),
                "manifest.views[{i}].view 不合法（需匹配 ^[a-z0-9][a-z0-9-_]*$）"
            );
            if let Err(e) = parse_view_body(obj) {
                anyhow::bail!("manifest.views[{i}] 的正文声明不合法：{e}");
            }
        }
    }
    Ok(())
}

/// 解析插件命令的声明式执行说明；只接受受限纯文本。
pub(crate) fn parse_command_prompt(obj: &Map<String, Value>) -> Result<Option<String>, String> {
    match obj.get("prompt") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => {
            if s.chars().count() > COMMAND_PROMPT_MAX {
                return Err(format!("prompt 超过 {COMMAND_PROMPT_MAX} 字符"));
            }
            if s.trim().is_empty() {
                Ok(None)
            } else {
                Ok(Some(s.clone()))
            }
        }
        Some(_) => Err("prompt 必须是字符串".into()),
    }
}

/// 解析插件命令的影响声明；只接受枚举与受限纯文本 / 数值，拒绝越权声明。
///
/// 校验在**登记**与**装配**两处共用：登记阶段整体拒绝非法 manifest；
/// 装配阶段跳过单条非法声明并记入 `problems`，不阻断其余能力。
pub(crate) fn parse_command_effect(
    obj: &Map<String, Value>,
) -> Result<(String, Option<WriteEffectDecl>, Option<WorkflowEffectDecl>), String> {
    let effect = match obj.get("effect") {
        None | Some(Value::Null) => "none".to_string(),
        Some(Value::String(s)) => {
            let s = s.trim();
            if !COMMAND_EFFECTS.contains(&s) {
                return Err(format!("effect 只能是 {}", COMMAND_EFFECTS.join(" / ")));
            }
            s.to_string()
        }
        Some(_) => return Err("effect 必须是字符串".into()),
    };
    let write_raw = obj.get("write").filter(|v| !v.is_null());
    let workflow_raw = obj.get("workflow").filter(|v| !v.is_null());
    match effect.as_str() {
        "none" => {
            if write_raw.is_some() || workflow_raw.is_some() {
                return Err("effect=none 时不得声明 write / workflow".into());
            }
            Ok(("none".into(), None, None))
        }
        "write-intent" => {
            if workflow_raw.is_some() {
                return Err("effect=write-intent 时不得声明 workflow".into());
            }
            let write =
                write_raw.ok_or_else(|| "effect=write-intent 必须声明 write.path".to_string())?;
            let obj = write
                .as_object()
                .ok_or_else(|| "write 必须是对象".to_string())?;
            let path = obj.get("path").and_then(Value::as_str).unwrap_or("").trim();
            if !is_relative_safe_path(path) {
                return Err(format!(
                    "write.path 必须是工作目录内的相对路径（不含 ..、绝对路径、盘符或控制字符），且长度 ≤ {WRITE_EFFECT_PATH_MAX}"
                ));
            }
            let purpose = match obj.get("purpose") {
                None | Some(Value::Null) => None,
                Some(Value::String(s)) => {
                    if s.chars().count() > WRITE_EFFECT_PURPOSE_MAX {
                        return Err(format!(
                            "write.purpose 超过 {WRITE_EFFECT_PURPOSE_MAX} 字符"
                        ));
                    }
                    if s.trim().is_empty() {
                        None
                    } else {
                        Some(s.clone())
                    }
                }
                Some(_) => return Err("write.purpose 必须是字符串".into()),
            };
            Ok((
                "write-intent".into(),
                Some(WriteEffectDecl {
                    path: path.to_string(),
                    purpose,
                }),
                None,
            ))
        }
        _ => {
            if write_raw.is_some() {
                return Err("effect=workflow-action 时不得声明 write".into());
            }
            let workflow = workflow_raw
                .ok_or_else(|| "effect=workflow-action 必须声明 workflow.title".to_string())?;
            let obj = workflow
                .as_object()
                .ok_or_else(|| "workflow 必须是对象".to_string())?;
            let title = obj
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            if title.is_empty() {
                return Err("workflow.title 不能为空".into());
            }
            if title.chars().count() > WORKFLOW_EFFECT_TITLE_MAX {
                return Err(format!(
                    "workflow.title 超过 {WORKFLOW_EFFECT_TITLE_MAX} 字符"
                ));
            }
            let mode = match obj.get("mode") {
                None | Some(Value::Null) => default_workflow_mode(),
                Some(Value::String(s))
                    if matches!(s.as_str(), "fanout" | "pipeline" | "copilot" | "custom") =>
                {
                    s.clone()
                }
                Some(Value::String(s)) => return Err(format!("workflow.mode 不合法：{s}")),
                Some(_) => return Err("workflow.mode 必须是字符串".into()),
            };
            let max_tasks = match obj.get("maxTasks") {
                None | Some(Value::Null) => default_workflow_max_tasks(),
                Some(v) => match v.as_i64() {
                    Some(n) if (1..=5).contains(&n) => n,
                    _ => return Err("workflow.maxTasks 取值 1–5".into()),
                },
            };
            Ok((
                "workflow-action".into(),
                None,
                Some(WorkflowEffectDecl {
                    title: title.to_string(),
                    mode,
                    max_tasks,
                }),
            ))
        }
    }
}

/// 写意图路径必须是工作目录内的相对路径：拒绝绝对路径、盘符、`..` 与控制字符。
pub(crate) fn is_relative_safe_path(path: &str) -> bool {
    if path.is_empty() || path.chars().count() > WRITE_EFFECT_PATH_MAX {
        return false;
    }
    if path.chars().any(|c| c.is_control()) {
        return false;
    }
    if path.starts_with('/') || path.starts_with('\\') {
        return false;
    }
    let bytes = path.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        return false;
    }
    let mut depth = 0usize;
    for comp in path.split(['/', '\\']) {
        match comp {
            "" | "." => continue,
            ".." => return false,
            _ => depth += 1,
        }
    }
    depth > 0
}

/// 解析视图的声明式正文；只接受纯文本，拒绝超长与非法类型。
pub(crate) fn parse_view_body(
    obj: &Map<String, Value>,
) -> Result<(Option<String>, Vec<String>), String> {
    let content = match obj.get("content") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) => {
            if s.chars().count() > VIEW_CONTENT_MAX {
                return Err(format!("content 超过 {VIEW_CONTENT_MAX} 字符"));
            }
            if s.trim().is_empty() {
                None
            } else {
                Some(s.clone())
            }
        }
        Some(_) => return Err("content 必须是字符串".into()),
    };
    let items = match obj.get("items") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(arr)) => {
            if arr.len() > VIEW_ITEMS_MAX {
                return Err(format!("items 超过 {VIEW_ITEMS_MAX} 条"));
            }
            let mut out = Vec::new();
            for (j, item) in arr.iter().enumerate() {
                let Some(text) = item.as_str() else {
                    return Err(format!("items[{j}] 必须是字符串"));
                };
                if text.chars().count() > VIEW_ITEM_MAX {
                    return Err(format!("items[{j}] 超过 {VIEW_ITEM_MAX} 字符"));
                }
                out.push(text.to_string());
            }
            out
        }
        Some(_) => return Err("items 必须是字符串数组".into()),
    };
    Ok((content, items))
}
