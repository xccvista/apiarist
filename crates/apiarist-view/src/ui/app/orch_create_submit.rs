//! 「新建编排」面板子任务行的提交序列化（台账 C5c）：行 → `orchestration/scope/create`
//! 的 `tasks[]`。与 `orch_create` 工具同源同校验（内核 `parse_task_specs`），本文件只做
//! 「文本 → JSON」整形：空标题行跳过（C5b 语义）、空 model / role / deps 省略、
//! command 仅 kind=command 时带上、kind=human 附 ask 对象（构造在 `orch_create_ask`）。
//! deps 下标非法或 branches JSON 解析失败返回带行号的中文错——落面板错误条，不发 RPC。

use serde_json::{json, Value};

use crate::ui::*;

use super::orch_create_ask::{build_ask, split_list};
use super::orch_create_tasks::OrchTaskRow;

/// 全部任务行 → tasks[] JSON。
///
/// # Errors
///
/// 某行 deps 含非负整数以外的 token，或 kind=human 行的 branches 不是合法 JSON 时，
/// 返回带面板行号的中文错误（提交中止，不发 RPC）。
pub(crate) fn serialize_create_tasks(
    rows: &[OrchTaskRow],
    cx: &Context<ApiaristView>,
) -> Result<Vec<Value>, String> {
    let mut out = Vec::with_capacity(rows.len());
    for (i, row) in rows.iter().enumerate() {
        let row_no = i + 1;
        let title = row.title.read(cx).value().trim().to_string();
        if title.is_empty() {
            // 空标题行视为未填跳过（C5b 语义，与无子任务旧行为一致）。
            continue;
        }
        let mut t = json!({ "title": title, "kind": row.kind });
        let model = row.model.read(cx).value().trim().to_string();
        if !model.is_empty() {
            t["model"] = json!(model);
        }
        if row.kind == "command" {
            let command = row.command.read(cx).value().trim().to_string();
            t["command"] = json!(command);
        }
        let role = row.role.read(cx).value().trim().to_string();
        if !role.is_empty() {
            t["role"] = json!(role);
        }
        let deps_raw = row.deps.read(cx).value().trim().to_string();
        if !deps_raw.is_empty() {
            let deps = parse_deps(&deps_raw)
                .map_err(|_| format!("第 {row_no} 行依赖下标必须是非负整数（逗号分隔，如 0,1）"))?;
            if !deps.is_empty() {
                t["deps"] = json!(deps);
            }
        }
        if row.kind == "human" {
            t["ask"] = build_ask(row, cx, row_no)?;
        }
        out.push(t);
    }
    Ok(out)
}

/// deps 文本 → 下标列表：逗号分隔、去重保序；含非负整数以外的 token 即错。
/// 越界 / 自引用不在本层判——那是内核 `parse_task_specs` 的职责（B5：UI 不猜）。
/// 单测见 `ui/tests_create_serialize.rs`（本文件带 `crate::ui::*` glob，就地放
/// `#[test]` 会被 gpui-kit 的 test 宏顶掉，见 `tests_real_view.rs` 头注）。
pub(crate) fn parse_deps(raw: &str) -> Result<Vec<usize>, ()> {
    let mut deps: Vec<usize> = Vec::new();
    for token in split_list(raw) {
        let idx: usize = token.parse().map_err(|_| ())?;
        if !deps.contains(&idx) {
            deps.push(idx);
        }
    }
    Ok(deps)
}
