//! 编排 task 行的增量部件与行交互状态：执行方式徽标、命令原文行、派生标记（B9）、
//! 作答入口（D8），以及证据展开 / 答题面板的内存态（[`OrchRowState`]）。

use std::collections::{HashMap, HashSet};

use gpui_kit::component::input::InputState;
use serde_json::Value;

use crate::ui::*;

use super::orch_labels::{one_line_text, task_kind_label};

/// 编排页 task 行的交互状态（仅内存态，不持久化）：证据区展开集合 +
/// D8 行内答题面板（展开中的决策 task / 已选选项 / 备注输入）。
pub(crate) struct OrchRowState {
    /// 证据区展开的 task id 集合（默认折叠）。
    pub evidence_open: HashSet<String>,
    /// 答题面板展开中的决策 task id（None = 没开；同一时刻至多一个）。
    pub ask_open: Option<String>,
    /// 答题面板已选选项（选项文案，按点击顺序；单选恒长度 ≤ 1）。
    pub ask_selected: Vec<String>,
    /// 答题面板的补充说明输入（只随答案落库、不参与分支路由，B5）。
    pub ask_note: Entity<InputState>,
}

impl OrchRowState {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<ApiaristView>) -> Self {
        Self {
            evidence_open: HashSet::new(),
            ask_open: None,
            ask_selected: Vec::new(),
            ask_note: cx
                .new(|cx| InputState::new(window, cx).placeholder("补充说明（可选，随答案落库）")),
        }
    }
}

/// 执行方式徽标：这条子任务是模型补全还是跑命令（`tasks.kind`，v23 起有列）。
pub(crate) fn orch_kind_badge(t: &Value) -> AnyElement {
    let tid = t["id"].as_str().unwrap_or("").to_string();
    let label = task_kind_label(t["kind"].as_str().unwrap_or(""));
    div()
        .id(format!("task-kind-{tid}"))
        .debug_selector(move || format!("task-kind-{tid}"))
        .px_1()
        .rounded_md()
        .bg(rgb(PANEL))
        .text_xs()
        .text_color(rgb(MUTED))
        .child(SharedString::from(label))
        .into_any()
}

/// B9 派生徽标：`dag.derived` 命中的任务挂「＋派生」。只用既有 token
/// （PANEL 底 + MUTED 字），不引入新颜色常量；gpui 本版本无 dashed 边框 API，
/// 虚线语义由台账落盘记录注明以徽标替代。
pub(crate) fn orch_derived_badge(task_id: &str, derived: bool) -> Option<AnyElement> {
    if !derived {
        return None;
    }
    Some(
        div()
            .id(format!("task-derived-{task_id}"))
            .debug_selector(move || format!("task-derived-{task_id}"))
            .px_1()
            .rounded_md()
            .bg(rgb(PANEL))
            .text_xs()
            .text_color(rgb(MUTED))
            .child(SharedString::from("＋派生"))
            .into_any(),
    )
}

/// B9 派生溯源行：「由「〈决策节点〉」按分支「〈选项〉」派生」，只有派生任务才有。
pub(crate) fn orch_derived_trace(
    traces: &HashMap<String, String>,
    task_id: &str,
) -> Option<AnyElement> {
    let text = traces.get(task_id)?;
    Some(
        div()
            .pl_8()
            .text_xs()
            .text_color(rgb(MUTED))
            .child(SharedString::from(text.clone()))
            .into_any(),
    )
}

/// D8 作答入口：等待作答的 human 决策节点行上的琥珀「去作答」钮。
/// 问题卡退场（cancelled / skipped）后调用方不再渲染它——终态行天然无作答入口。
pub(crate) fn orch_answer_button(view: &Entity<ApiaristView>, task_id: &str) -> AnyElement {
    let v = view.clone();
    let open_id = task_id.to_string();
    div()
        .id(format!("task-answer-{task_id}"))
        .debug_selector(move || format!("task-answer-{task_id}"))
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(WARN))
        .cursor_pointer()
        .text_xs()
        .text_color(rgb(WARN))
        .on_click(move |_, window, cx| {
            AppContext::update_entity(cx, &v, |this, cx| {
                this.open_task_answer(open_id.clone(), window, cx);
            });
        })
        .child(SharedString::from("去作答"))
        .into_any()
}

/// 命令原文行：只有 command 子任务才有，单行截断后挂在标题下面。
/// 返回 `None` 表示这一行不该出现（llm 子任务 / 命令文本为空）。
pub(crate) fn orch_command_line(t: &Value) -> Option<AnyElement> {
    if t["kind"].as_str().unwrap_or("") != "command" {
        return None;
    }
    let tid = t["id"].as_str().unwrap_or("").to_string();
    let cmd = one_line_text(t["command"].as_str().unwrap_or(""), 160);
    if cmd.is_empty() {
        return None;
    }
    Some(
        div()
            .id(format!("task-command-{tid}"))
            .debug_selector(move || format!("task-command-{tid}"))
            .pl_8()
            .text_xs()
            .text_color(rgb(MUTED))
            .child(SharedString::from(format!("命令：{cmd}")))
            .into_any(),
    )
}
