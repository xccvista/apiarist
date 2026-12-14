//! capability：assemble。

use anyhow::Result;

use crate::state::Store;

use super::*;

pub fn assemble(store: &Store, project_id: Option<&str>) -> Result<Assembly> {
    let mut out = Assembly::default();
    // `list_capabilities` 默认只返回已启用项，且已按项目可见性过滤。
    let caps = store.list_capabilities(None, project_id, false)?;
    for cap in caps {
        if cap.status != "valid" || !cap.enabled {
            continue;
        }
        if cap.kind == "skill" {
            let slug = cap.id.clone();
            if push_command(
                &mut out,
                CommandContribution {
                    capability_id: cap.id.clone(),
                    kind: cap.kind.clone(),
                    slug,
                    title: cap.name.clone(),
                    description: cap.description.clone(),
                    triggers: cap.triggers.clone(),
                    risk: "medium".into(),
                    prompt: None,
                    effect: "none".into(),
                    write: None,
                    workflow: None,
                },
            ) {
                continue;
            }
        }
        let manifest = match store.capability_manifest(&cap.kind, &cap.id) {
            Ok(Some(m)) => m,
            Ok(None) => continue,
            Err(e) => {
                out.problems
                    .push(format!("{}/{} 读取 manifest 失败：{e}", cap.kind, cap.id));
                continue;
            }
        };
        if cap.kind == "plugin" {
            collect_plugin(&cap.id, &manifest, &mut out);
        }
    }
    out.commands.sort_by(|a, b| a.slug.cmp(&b.slug));
    out.views.sort_by(|a, b| {
        (a.slot.as_str(), a.view.as_str()).cmp(&(b.slot.as_str(), b.view.as_str()))
    });
    Ok(out)
}

/// 解析 `/slug` 命令：只认已装配的命令贡献点。
///
/// - 返回 `None` 表示不是贡献点命令（调用方继续走内置命令 / 未知命令）；
/// - Skill 命令在**激活阶段**读取 `SKILL.md` 正文（FR-CAP-05）；
/// - 本函数不写状态、不执行插件代码；激活计数与审计由调用方决定。
pub fn resolve_command(
    store: &Store,
    project_id: Option<&str>,
    slug: &str,
) -> Result<Option<ResolvedCommand>> {
    let slug = slug.trim().trim_start_matches('/');
    if slug.is_empty() {
        return Ok(None);
    }
    let assembly = assemble(store, project_id)?;
    let Some(contribution) = assembly.commands.into_iter().find(|c| c.slug == slug) else {
        return Ok(None);
    };
    let skill_content = if contribution.kind == "skill" {
        let row = store
            .get_capability("skill", &contribution.capability_id)?
            .ok_or_else(|| anyhow::anyhow!("Skill 不存在：{}", contribution.capability_id))?;
        match skill_dir(row.path.as_deref()) {
            Some(dir) => Some(read_skill_document(&dir)?.content),
            None => None,
        }
    } else {
        None
    };
    Ok(Some(ResolvedCommand {
        contribution,
        skill_content,
    }))
}

/// 把命令贡献点转成本轮模型指令；没有执行体时返回 `None`。
///
/// - Skill：使用激活时读取的 `SKILL.md` 正文；
/// - 插件：使用 manifest 声明的 `prompt`；
/// - 指令只进入本轮 system 消息，不改写用户消息、也不执行代码。
pub fn command_instruction(resolved: &ResolvedCommand, arg: &str) -> Option<String> {
    let c = &resolved.contribution;
    let body = match c.kind.as_str() {
        "skill" => resolved.skill_content.as_deref()?,
        _ => c.prompt.as_deref()?,
    };
    let arg = arg.trim();
    let ask = if arg.is_empty() {
        "（未提供参数；请先说明该命令需要什么输入，不要臆造数据。）"
    } else {
        arg
    };
    Some(format!(
        "本轮通过命令 /{slug}（来源：{kind}「{title}」）触发。\n\
         请严格按照以下声明执行，不得越出工具与授权边界：\n\
         ---\n{body}\n---\n\
         用户请求：{ask}",
        slug = c.slug,
        kind = c.kind,
        title = c.title,
        body = body,
        ask = ask,
    ))
}
