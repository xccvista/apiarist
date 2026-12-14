//! 「新建编排」面板 human 决策节点的 ask 编辑面（台账 C5c）：question / options /
//! branches 三输入 + ask 对象构造。语义校验权始终在内核 `human_ask::validate_ask`
//! （创建期定稿，B4），GUI 只做「文本 → JSON」整形、不猜语义（B5）：branches 留空
//! 发空对象（合法 = 无派生分支）；JSON 解析失败在本层报中文错，解析成功但形状不对
//! （如键不在选项里）由内核报错落回面板错误条。

use gpui_kit::component::input::Input;
use gpui_kit::InteractiveElement;
use serde_json::{json, Value};

use crate::ui::*;

use super::orch_create_tasks::OrchTaskRow;

/// kind=human 行的 ask 子行：问题 / 选项（逗号分隔）/ 分支 JSON（可空）。
pub(crate) fn render_create_task_ask(i: usize, row: &OrchTaskRow) -> AnyElement {
    div()
        .flex()
        .flex_row()
        .gap_1()
        .child(
            div()
                .flex_1()
                .debug_selector(move || format!("orch-task-row-ask-question-{i}"))
                .child(Input::new(&row.ask_question)),
        )
        .child(
            div()
                .flex_1()
                .debug_selector(move || format!("orch-task-row-ask-options-{i}"))
                .child(Input::new(&row.ask_options)),
        )
        .child(
            div()
                .flex_1()
                .debug_selector(move || format!("orch-task-row-ask-branches-{i}"))
                .child(Input::new(&row.ask_branches)),
        )
        .into_any()
}

/// 行 → ask 对象（只整形不校验）：question 原样；options 逗号分隔去空项；
/// branches 留空 = `{}`，否则按 JSON 解析——失败返回带行号的中文错。
///
/// # Errors
///
/// branches 填了内容但不是合法 JSON 时返回带行号的中文错误。
pub(crate) fn build_ask(
    row: &OrchTaskRow,
    cx: &Context<ApiaristView>,
    row_no: usize,
) -> Result<Value, String> {
    let question = row.ask_question.read(cx).value().trim().to_string();
    let options_raw = row.ask_options.read(cx).value().trim().to_string();
    let options: Vec<Value> = split_list(&options_raw)
        .into_iter()
        .map(|o| json!(o))
        .collect();
    let branches_raw = row.ask_branches.read(cx).value().trim().to_string();
    let branches = if branches_raw.is_empty() {
        json!({})
    } else {
        serde_json::from_str::<Value>(&branches_raw)
            .map_err(|_| format!("第 {row_no} 行分支必须是合法 JSON 对象（可留空 = 无派生分支）"))?
    };
    Ok(json!({
        "question": question,
        "options": options,
        "branches": branches,
    }))
}

/// 按中/英文逗号切分、逐项去空白、丢弃空项（选项与依赖下标共用）。
pub(crate) fn split_list(raw: &str) -> Vec<String> {
    raw.split(|c| [',', '，'].contains(&c))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}
