//! 内置编排 skill：唯一的「文档型」内置能力资产。
//!
//! 编排工具（`orch_create` / `orch_status` / `orch_cancel`）是常驻内建工具；本 skill 是它们的
//! 使用说明——模型读 `## 摘要` 段知道「何时该编排、如何拆分」，全文落在
//! `<data_dir>/skills/orchestration/SKILL.md` 并注册为 builtin 能力，能力中心可查看 / 修改
//! （满足「黑箱能力必须提供可查看、可修改的文本入口」这条硬约束）。
//!
//! FR-CAP-13「能力注册默认停用」针对的是**第三方**能力的自动激活；本 skill 是产品自带的内置
//! 能力（类比内置行业包 `ensure_builtin_pack`），注册后显式启用。摘要常驻**不依赖**启用位：
//! 它读 SKILL.md 的摘要段，服务内建工具文档；启用位只影响能力中心的「已启用」展示与斜杠命令。

use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

use super::orch_skill_md::{ORCH_SKILL_MD, ORCH_SKILL_VERSION};

/// 能力 id（稳定键：能力中心定位、启停、manifest 读取都靠它）。
pub const ORCH_SKILL_ID: &str = "orchestration";
/// 能力名（能力中心展示）。
pub const ORCH_SKILL_NAME: &str = "编排";
/// skill 目录位置：`<data_dir>/skills/orchestration`。
pub fn orch_skill_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("skills").join(ORCH_SKILL_ID)
}

/// 启动时把 SKILL.md 落到 data_dir（幂等 + 版本比较，C8+D6/OD6A）：
/// - 文件不存在 → 写入内置全文（首装）；
/// - 版本标记不低于内置版本 → 不动文件（用户改过的新版文件保住用户修改）；
/// - 标记缺失（1.3.0 之前的存量种子 / 用户手建）或标记版本更低 → 以内置全文覆盖，
///   覆盖前把旧文件备份为 SKILL.md.bak，用户修改可回溯。
///
/// 返回 skill 目录路径（供能力登记）。
pub fn ensure_orch_skill(data_dir: &Path) -> Result<PathBuf> {
    let dir = orch_skill_dir(data_dir);
    let skill_md = dir.join("SKILL.md");
    if skill_md.exists() {
        let current = std::fs::read_to_string(&skill_md)
            .with_context(|| format!("读取 SKILL.md 失败 {}", skill_md.display()))?;
        if !skill_is_stale(&current) {
            return Ok(dir);
        }
        std::fs::copy(&skill_md, dir.join("SKILL.md.bak"))
            .with_context(|| format!("备份旧 SKILL.md 失败 {}", skill_md.display()))?;
        std::fs::write(&skill_md, ORCH_SKILL_MD)
            .with_context(|| format!("写入 SKILL.md 失败 {}", skill_md.display()))?;
        return Ok(dir);
    }
    std::fs::create_dir_all(&dir)
        .with_context(|| format!("创建 skill 目录失败 {}", dir.display()))?;
    std::fs::write(&skill_md, ORCH_SKILL_MD)
        .with_context(|| format!("写入 SKILL.md 失败 {}", skill_md.display()))?;
    Ok(dir)
}

/// 落盘 SKILL.md 是否过期（需以内置全文覆盖）：缺版本标记或标记版本低于内置版本。
fn skill_is_stale(content: &str) -> bool {
    match skill_marker_version(content) {
        Some(v) => version_lt(v, ORCH_SKILL_VERSION),
        None => true,
    }
}

/// 取版本标记行（`<!-- apiarist-orch-skill: x.y.z -->`）里的版本号；无标记返回 None。
fn skill_marker_version(content: &str) -> Option<&str> {
    const PREFIX: &str = "<!-- apiarist-orch-skill:";
    content
        .lines()
        .map(str::trim)
        .find_map(|line| line.strip_prefix(PREFIX))
        .map(|rest| rest.split("-->").next().unwrap_or("").trim())
}

/// 版本号按段数值比较，a < b 返回 true。缺失段与非数字段按 0——
/// 不能用字符串比较（"1.10.0" 会误判小于 "1.9.0"）。
fn version_lt(a: &str, b: &str) -> bool {
    let segs = |v: &str| {
        v.split('.')
            .map(|s| s.trim().parse::<u64>().unwrap_or(0))
            .collect::<Vec<u64>>()
    };
    let (pa, pb) = (segs(a), segs(b));
    for i in 0..pa.len().max(pb.len()) {
        let (x, y) = (
            pa.get(i).copied().unwrap_or(0),
            pb.get(i).copied().unwrap_or(0),
        );
        if x != y {
            return x < y;
        }
    }
    false
}

/// 登记 / 刷新内置编排能力并显式启用。幂等：已存在则只刷新 path / 名称 / 描述与启用位。
///
/// 用 `paths::data_dir()` 定位 skill 目录，与内核其余本机路径同一口径（`APIARIST_DATA_DIR` 可覆盖）。
pub fn ensure_orch_capability(store: &crate::state::Store) -> Result<()> {
    let dir = ensure_orch_skill(&crate::paths::data_dir())?;
    let dir_str = dir.to_string_lossy().to_string();
    let manifest = serde_json::json!({
        "kind": "skill",
        "id": ORCH_SKILL_ID,
        "name": ORCH_SKILL_NAME,
        "version": ORCH_SKILL_VERSION,
        "description": "编排工具使用说明：何时编排、如何拆分、参数边界与进度回调。",
    });
    store.register_capability(crate::state::CapabilityInput {
        kind: "skill",
        id: ORCH_SKILL_ID,
        name: ORCH_SKILL_NAME,
        version: Some(ORCH_SKILL_VERSION),
        description: Some("编排工具使用说明（orch_create / orch_status / orch_cancel）。"),
        scope: "builtin",
        project_id: None,
        path: Some(&dir_str),
        manifest: &manifest,
        triggers: &[],
        source: "builtin",
    })?;
    // 内置能力：注册即启用（类比内置行业包；非第三方插件，不受 FR-CAP-13「默认停用」约束）。
    store.set_capability_enabled("skill", ORCH_SKILL_ID, true)?;
    Ok(())
}

/// 提取 SKILL.md 的 `## 摘要` 段正文（供 system prompt 常驻注入）。
///
/// 优先读文件（用户的修改即时生效）；文件缺失或无摘要段时回退内置常量。读取失败不阻断：
/// 最差情况回退常量，绝不因为一个文档资产让对话起不来。
pub fn orch_skill_summary() -> String {
    let path = orch_skill_dir(&crate::paths::data_dir()).join("SKILL.md");
    let content = std::fs::read_to_string(&path)
        .ok()
        .unwrap_or_else(|| ORCH_SKILL_MD.to_string());
    extract_summary(&content)
        .or_else(|| extract_summary(ORCH_SKILL_MD))
        .unwrap_or_default()
}

/// 把编排 skill 摘要追加到 system prompt 末尾（常驻注入）。
///
/// 模型每轮都要知道「何时该编排、如何拆分」，否则永远不会主动想到用编排工具。摘要为空
/// （读取与回退都失败）时原样返回——绝不因为一个文档资产让对话起不来。
pub fn append_orch_summary(system_prompt: String) -> String {
    let summary = orch_skill_summary();
    if summary.is_empty() {
        system_prompt
    } else {
        format!("{system_prompt}\n\n[编排 · 内置 skill 摘要]\n{summary}")
    }
}

/// 取 `## 摘要` 与下一个 `## ` 标题之间的非空正文；没有摘要段返回 `None`。
fn extract_summary(md: &str) -> Option<String> {
    let mut in_section = false;
    let mut buf: Vec<String> = Vec::new();
    for line in md.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("## ") {
            if in_section {
                break;
            }
            if trimmed == "## 摘要" {
                in_section = true;
            }
        } else if in_section && !trimmed.is_empty() {
            buf.push(line.to_string());
        }
    }
    if buf.is_empty() {
        None
    } else {
        Some(buf.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_summary_reads_section_body() {
        let md = "# 标题\n\n## 摘要\n第一句。\n第二句。\n\n## 何时编排\n- 别的\n";
        let s = extract_summary(md).expect("应有摘要段");
        assert!(s.contains("第一句。"));
        assert!(s.contains("第二句。"));
        assert!(!s.contains("何时编排"), "摘要段不应吞进下一节");
    }

    #[test]
    fn extract_summary_missing_section_returns_none() {
        assert!(extract_summary("# 标题\n## 别的\n正文\n").is_none());
    }

    #[test]
    fn builtin_skill_md_has_summary_section() {
        // 常量本身必须含摘要段，否则 orch_skill_summary 回退逻辑会拿到空串。
        assert!(extract_summary(ORCH_SKILL_MD).is_some());
    }

    #[test]
    fn append_orch_summary_appends_to_base() {
        // 摘要来自内置常量（或已 seed 的文件），两者都含编排工具名；基础提示原样保留在前。
        let out = append_orch_summary("基础提示".to_string());
        assert!(out.starts_with("基础提示"), "基础提示应保留：{out}");
        assert!(out.contains("编排"), "应注入编排摘要：{out}");
        assert!(out.contains("orch_create"), "摘要应点明工具名：{out}");
    }
}
