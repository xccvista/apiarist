//! 编排角色绑定设置（OD5A）。
//!
//! value 形态：`{"version":1,"roles":[{role,name_zh,model,prompt,source}]}`。
//! `settings.rs` 只负责接线，默认值、校验与读写助手集中在此文件。

use crate::audit::{self, AuditEvent};
use crate::state::Store;
use anyhow::Result;
use serde_json::{json, Value};

pub const KEY: &str = "orch.roleBindings";

// 内置角色 prompt 是 worker 的默认委派边界：只做任务卡列出的窄范围工作，
// 不把「全量门禁 / 测试覆盖」这类系统级验收塞进单卡，避免本地模型被撑大。
// 任务粒度与实测依据见 docs/design/orch-task-granularity-spec.md；裁定见 ADR 0033。
pub const BUILTIN: [(&str, &str, &str); 4] = [
    (
        "research",
        "调研",
        "你扮演调研角色：只依据任务卡内联材料做只读提取，输出结论并逐条标注 文件:行号；不修改任何文件；缺证据写 UNKNOWN；只做任务卡列出的范围。",
    ),
    (
        "implement",
        "实现",
        "你扮演实现角色：只按任务卡完成指定的单文件窄改，只跑任务卡列出的定向检查；不跑全量门禁；不新增依赖、不改接口；做不完立即停止并按模板报告。",
    ),
    (
        "review",
        "审查",
        "你扮演审查角色：只读审查任务卡指定的单个文件或 ≤80 行 diff，最多列 3 条问题，每条带 文件:行号 与原文引用；不修改文件；无问题也须写明检查了哪些项。",
    ),
    (
        "refactor",
        "重构",
        "你扮演重构角色：只在任务卡指定文件内做行为不变的小结构搬移，只跑任务卡列出的定向检查；不跑全量门禁；超出范围立即停止并报告。",
    ),
];

pub fn builtin() -> Value {
    json!({
        "version": 1,
        "roles": BUILTIN.iter().map(|(role, name_zh, prompt)| json!({
            "role": *role,
            "name_zh": *name_zh,
            "model": "",
            "prompt": *prompt,
            "source": "builtin"
        })).collect::<Vec<Value>>()
    })
}

pub fn validate(v: &Value) -> Result<()> {
    if !v.is_object() {
        return Err(anyhow::anyhow!("角色绑定必须是对象"));
    }

    let version = v.get("version").and_then(|x| x.as_i64());
    if version != Some(1) {
        return Err(anyhow::anyhow!("角色绑定 version 仅支持 1"));
    }

    let roles = v
        .get("roles")
        .and_then(|x| x.as_array())
        .ok_or_else(|| anyhow::anyhow!("角色绑定 roles 必须是数组"))?;

    let mut seen: Vec<&str> = Vec::new();
    for (i, item) in roles.iter().enumerate() {
        if !item.is_object() {
            return Err(anyhow::anyhow!("角色绑定第 {i} 项必须是对象"));
        }

        let role = item
            .get("role")
            .and_then(|x| x.as_str())
            .map(str::trim)
            .unwrap_or_default();
        if role.is_empty() {
            return Err(anyhow::anyhow!("角色绑定第 {i} 项缺少 role"));
        }
        if seen.contains(&role) {
            return Err(anyhow::anyhow!("角色绑定 role 重复: {role}"));
        }
        seen.push(role);

        for field in ["name_zh", "model", "prompt"] {
            if let Some(val) = item.get(field) {
                if !val.is_string() {
                    return Err(anyhow::anyhow!("角色绑定 {role} 的 {field} 必须是字符串"));
                }
            }
        }

        let source = item.get("source").and_then(|x| x.as_str());
        if source != Some("builtin") && source != Some("imported") {
            return Err(anyhow::anyhow!(
                "角色绑定 {role} 的 source 仅支持 builtin / imported"
            ));
        }
    }

    Ok(())
}

pub fn get(store: &Store) -> Result<Value> {
    Ok(store.settings_get(KEY)?.unwrap_or_else(builtin))
}

/// 按角色键查绑定条目（D5：`resolve_for` 与角色 prompt 消费）。
/// 表未配置 / 角色未绑定返回 None；读取失败 warn 后按未绑定处理——
/// 角色路由只是执行提示，不应因设置读取故障阻断任务执行。
pub fn find(store: &Store, role: &str) -> Option<Value> {
    let bindings = match get(store) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("角色绑定读取失败，按未绑定处理: {e}");
            return None;
        }
    };
    bindings
        .get("roles")
        .and_then(|x| x.as_array())?
        .iter()
        .find(|entry| entry.get("role").and_then(|x| x.as_str()) == Some(role))
        .cloned()
}

/// 写入角色绑定。`author_source` 标注 author 身份来源（`client` / `default` /
/// `server`），本地单用户应用无身份基础设施时审计仍可甄别自报身份（缺口 #4 同类）。
pub fn set(store: &Store, v: &Value, author: &str, author_source: &str) -> Result<()> {
    validate(v)?;
    store.settings_set(KEY, v)?;

    let mut ev = AuditEvent::new(None, "orch.roles.set");
    ev.detail = Some(json!({
        "bindings": v,
        "author": author,
        "author_source": author_source,
    }));
    audit::record(store, ev);

    Ok(())
}

#[cfg(test)]
mod tests;
