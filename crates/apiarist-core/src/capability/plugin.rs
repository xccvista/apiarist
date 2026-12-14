//! capability：plugin。

use anyhow::{Context, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};

use super::*;

pub(crate) fn push_command(out: &mut Assembly, cmd: CommandContribution) -> bool {
    if let Some(existing) = out.commands.iter().find(|c| c.slug == cmd.slug) {
        out.problems.push(format!(
            "命令 slug 冲突：{}（{} 与 {}）",
            cmd.slug, existing.capability_id, cmd.capability_id
        ));
        return true;
    }
    out.commands.push(cmd);
    false
}

pub(crate) fn collect_plugin(capability_id: &str, manifest: &Value, out: &mut Assembly) {
    if let Some(commands) = manifest.get("commands").and_then(Value::as_array) {
        for (i, item) in commands.iter().enumerate() {
            let Some(obj) = item.as_object() else {
                out.problems
                    .push(format!("{capability_id}.commands[{i}] 不是对象"));
                continue;
            };
            let slug = obj.get("slug").and_then(Value::as_str).unwrap_or("");
            let title = obj.get("title").and_then(Value::as_str).unwrap_or("");
            if !is_slug(slug) || title.trim().is_empty() {
                out.problems.push(format!(
                    "{capability_id}.commands[{i}] 缺少合法 slug / title"
                ));
                continue;
            }
            let risk = obj
                .get("risk")
                .and_then(Value::as_str)
                .filter(|r| matches!(*r, "low" | "medium" | "high"))
                .unwrap_or("medium")
                .to_string();
            let prompt = match parse_command_prompt(obj) {
                Ok(p) => p,
                Err(e) => {
                    out.problems.push(format!(
                        "{capability_id}.commands[{i}] prompt 声明不合法：{e}"
                    ));
                    continue;
                }
            };
            // 契约 v2：装配阶段再校验一次 effect，非法声明跳过并记问题（不阻断其他能力）。
            let (effect, write, workflow) = match parse_command_effect(obj) {
                Ok(v) => v,
                Err(e) => {
                    out.problems.push(format!(
                        "{capability_id}.commands[{i}] effect 声明不合法：{e}"
                    ));
                    continue;
                }
            };
            let cmd = CommandContribution {
                capability_id: capability_id.to_string(),
                kind: "plugin".into(),
                slug: slug.to_string(),
                title: title.to_string(),
                description: obj
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                triggers: Vec::new(),
                risk,
                prompt,
                effect,
                write,
                workflow,
            };
            push_command(out, cmd);
        }
    }
    if let Some(views) = manifest.get("views").and_then(Value::as_array) {
        for (i, item) in views.iter().enumerate() {
            let Some(obj) = item.as_object() else {
                out.problems
                    .push(format!("{capability_id}.views[{i}] 不是对象"));
                continue;
            };
            let slot = obj.get("slot").and_then(Value::as_str).unwrap_or("");
            let view = obj.get("view").and_then(Value::as_str).unwrap_or("");
            if !VIEW_SLOTS.contains(&slot) {
                out.problems
                    .push(format!("{capability_id}.views[{i}] 插槽未获准：{slot}"));
                continue;
            }
            if !is_slug(view) {
                out.problems
                    .push(format!("{capability_id}.views[{i}] view 不合法：{view}"));
                continue;
            }
            let title = obj
                .get("title")
                .and_then(Value::as_str)
                .filter(|t| !t.trim().is_empty())
                .unwrap_or(view);
            let (content, items) = match parse_view_body(obj) {
                Ok(v) => v,
                Err(e) => {
                    out.problems
                        .push(format!("{capability_id}.views[{i}] 正文声明不合法：{e}"));
                    continue;
                }
            };
            if out.views.iter().any(|v| v.slot == slot && v.view == view) {
                out.problems.push(format!(
                    "{capability_id}.views[{i}] 与已装配视图重复：{slot}/{view}"
                ));
                continue;
            }
            out.views.push(ViewContribution {
                capability_id: capability_id.to_string(),
                kind: "plugin".into(),
                slot: slot.to_string(),
                view: view.to_string(),
                title: title.to_string(),
                content,
                items,
            });
        }
    }
}

/// 读取 Skill 的 `SKILL.md` 与 `references/`、`scripts/` 下的文件清单。
/// 只在激活阶段调用；单文件上限 256 KiB，目录只扫一层，避免把整棵工作区读进来。
pub fn read_skill_document(dir: &Path) -> Result<SkillDocument> {
    anyhow::ensure!(dir.is_dir(), "Skill 路径不是目录：{}", dir.display());
    let skill_md = dir.join("SKILL.md");
    let bytes =
        std::fs::read(&skill_md).with_context(|| format!("读取 {} 失败", skill_md.display()))?;
    anyhow::ensure!(bytes.len() <= 256 * 1024, "SKILL.md 超过 256 KiB，拒绝加载");
    let content = String::from_utf8(bytes).context("SKILL.md 不是合法 UTF-8")?;

    let mut files = Vec::new();
    for sub in ["references", "scripts"] {
        let sub_dir = dir.join(sub);
        if !sub_dir.is_dir() {
            continue;
        }
        for entry in std::fs::read_dir(&sub_dir)
            .with_context(|| format!("读取目录 {} 失败", sub_dir.display()))?
        {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                files.push(format!("{sub}/{}", entry.file_name().to_string_lossy()));
            }
            if files.len() >= 100 {
                break;
            }
        }
    }
    files.sort();
    Ok(SkillDocument {
        path: dir.to_string_lossy().to_string(),
        content,
        files,
    })
}

/// 解析 Skill 目录（账本 `path`）；空路径返回 `None`。
pub fn skill_dir(path: Option<&str>) -> Option<PathBuf> {
    path.map(str::trim)
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}

pub(crate) fn is_slug(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_lowercase() || c.is_ascii_digit() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}
