//! industry：brief。把行业包摘要常驻注入本轮 system。
//!
//! 为什么需要：行业包声明了生命周期、业务流程与阶段门，但内核此前只在「定时编排校验」
//! （`schedule::ops`）与「工具生成预览」（`dispatch::industry_pack`）里消费它们，
//! 一轮对话的 system 里一个字都没有——用户在行业 tab 选了包，对话表现却和没选一样。
//! 会话侧其实早留了锚点（`sessions.industry_rev` 建会话时从项目快照、`session/upgrade_industry`
//! 可升修订），缺的一直是「读出来送进上下文」这一环。
//!
//! 注入策略（2026-12-14 用户裁定）：身份行 + 摘要 + lifecycle/flows/gates 三组声明
//! **全量注入、不设长度上限**；其余声明组与模板资产不进 system，由指引行告诉模型
//! 按需读取项目目录下的包快照。此前的 1200 字符截断会把多阶段包的生命周期拦腰
//! 砍断——半截声明比不注入更糟。
//!
//! 与 [`crate::capability::append_orch_summary`] 同一范式：取不到就原样返回，
//! 绝不因为行业包读不出来让对话起不来。

use anyhow::Result;
use serde_json::Value;

use crate::industry::columns::join_decl_item;
use crate::state::{SessionRow, Store};

/// 会话所属项目的行业包身份行 + 摘要 + 流程清单。
///
/// 注入失败（项目/包/修订任一环读不出来）一律降级成「本轮没有行业」，只记日志。
pub fn append_industry_brief(system_prompt: String, store: &Store, sess: &SessionRow) -> String {
    match industry_brief(store, sess) {
        Ok(Some(brief)) => format!("{system_prompt}\n\n{brief}"),
        Ok(None) => system_prompt,
        Err(e) => {
            log::warn!("行业包摘要注入跳过（会话 {}）：{e}", sess.id);
            system_prompt
        }
    }
}

/// 组装注入正文；`None` = 该会话没有可用的行业包（未归属项目 / 项目未绑定 / 包已删除）。
fn industry_brief(store: &Store, sess: &SessionRow) -> Result<Option<String>> {
    let Some(pid) = sess.project_id.as_deref() else {
        return Ok(None);
    };
    let Some(project) = store.get_project(pid)? else {
        return Ok(None);
    };
    let Some(pack_id) = project.industry.as_deref() else {
        return Ok(None);
    };
    let Some(pack) = store.get_industry_pack(pack_id)? else {
        return Ok(None);
    };
    if pack.deleted {
        return Ok(None);
    }
    // 会话固定修订优先：会话是绑着某个修订建的，不能因为项目后来换了包就跟着漂。
    let rev = sess.industry_rev.unwrap_or(pack.rev);
    let data = store
        .get_pack_revision(pack_id, rev)?
        .map(|r| r.data)
        .unwrap_or_default();
    Ok(Some(render(
        pack_id,
        &pack.name,
        &pack.version,
        pack.summary.as_deref(),
        rev,
        &data,
    )))
}

/// 身份行 + 包摘要 + 三组流程声明 + 按需读取指引。只取「模型照着做要用到的」字段，
/// 不整包塞进去（`artifact` / `permissions` / `surfaces` 等由各自的裁决路径消费）。
fn render(
    pack_id: &str,
    name: &str,
    version: &str,
    summary: Option<&str>,
    rev: i64,
    data: &Value,
) -> String {
    let mut out = format!("[行业 · {name} v{version} · 修订 {rev}]");
    if let Some(s) = summary.map(str::trim).filter(|s| !s.is_empty()) {
        out.push('\n');
        out.push_str(s);
    }
    for (key, title) in GROUP_TITLES {
        let lines = group_lines(data.get(key), key);
        if !lines.is_empty() {
            out.push_str(&format!("\n{title}：{}", lines.join("；")));
        }
    }
    out.push_str(&format!(
        "\n其余行业包声明（产物契约 / 证据 / 裁定语义 / 检查工具 / 数据源 / 权限）与模板资产不在本段注入；需要时用只读工具读取项目目录下 .apiarist/industry/packs/{pack_id}-r*.json 包快照；读不到时向用户确认，不要凭空编造声明内容。"
    ));
    out
}

/// 注入的组及其在 system 里的中文小标题。列标签不在这里定义——取自
/// [`super::columns::columns_of`]，与行业包详情页渲染同一份。
const GROUP_TITLES: [(&str, &str); 3] = [
    ("lifecycle", "阶段"),
    ("flows", "业务流程"),
    ("gates", "阶段门"),
];

/// 一组声明 → 带列标签的行。空行（整项无非空内容）跳过。
fn group_lines(v: Option<&Value>, group: &str) -> Vec<String> {
    let Some(arr) = v.and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .map(|item| join_decl_item(item, group))
        .filter(|s| !s.is_empty())
        .collect()
}
