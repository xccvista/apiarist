//! 「新建编排」面板的子任务编辑区（台账 C5b / C5c）：标题 / kind / model / command
//! 主行 + 依赖 / 角色子行 + kind=human 时的 ask 行（`orch_create_ask`）+ 增删行。
//! 提交时行序列化为 `orchestration/scope/create` 的 `tasks[]`（序列化在
//! `orch_create_submit`，调用点 `orchestration_setup::create_orchestration`），
//! 内核经 `parse_task_specs` 解析——与 `orch_create` 工具同一套，校验权在内核：
//! 空标题行视为未填跳过，kind=command 缺 command、human 缺 ask 等由内核报错落回
//! 面板错误条；deps 下标 / branches JSON 的整形错误在本侧带行号报出。
//!
//! 单独成文件的原因：`create_panel.rs` 已 200 行，塞进去必爆行数门禁（C5b 卡面）。

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::test_selectors as sel;
use crate::ui::*;

use super::orch_create_ask::render_create_task_ask;

/// 一行子任务草稿。kind 三态 llm / command / human（C5c 补齐 human——ask 对象
/// 由行内三个专用输入承载，语义校验仍在内核 `human_ask::validate_ask`）。
pub(crate) struct OrchTaskRow {
    pub(crate) title: Entity<InputState>,
    /// "llm" | "command" | "human"（默认 llm；点击行内 kind 钮按序循环）。
    pub(crate) kind: String,
    pub(crate) model: Entity<InputState>,
    /// 仅 kind=command 时渲染并随提交发送。
    pub(crate) command: Entity<InputState>,
    /// 依赖的上游行下标，逗号分隔（C5c；custom 模式生效，越界 / 自引用由内核拒）。
    pub(crate) deps: Entity<InputState>,
    /// 角色绑定键（C5c，台账 D5；留空 = 未绑定，worker 走 resolve_for 回落）。
    pub(crate) role: Entity<InputState>,
    /// 以下三个仅 kind=human 时渲染并随提交发送（ask 对象，构造在 `orch_create_ask`）。
    pub(crate) ask_question: Entity<InputState>,
    pub(crate) ask_options: Entity<InputState>,
    pub(crate) ask_branches: Entity<InputState>,
}

impl OrchTaskRow {
    pub(crate) fn new(window: &mut Window, cx: &mut Context<ApiaristView>) -> Self {
        Self {
            title: cx.new(|cx| InputState::new(window, cx).placeholder("子任务标题（必填）")),
            kind: "llm".to_string(),
            model: cx.new(|cx| InputState::new(window, cx).placeholder("模型（留空用默认）")),
            command: cx.new(|cx| {
                InputState::new(window, cx).placeholder("shell 命令（kind=command 必填）")
            }),
            deps: cx.new(|cx| {
                InputState::new(window, cx).placeholder("依赖：上游行下标，逗号分隔（custom 生效）")
            }),
            role: cx.new(|cx| InputState::new(window, cx).placeholder("角色键（留空=未绑定）")),
            ask_question: cx
                .new(|cx| InputState::new(window, cx).placeholder("决策问题（kind=human 必填）")),
            ask_options: cx
                .new(|cx| InputState::new(window, cx).placeholder("选项，逗号分隔（至少 1 个）")),
            ask_branches: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("分支 JSON（可空=无派生；如 {\"通过\":[{\"title\":\"收尾\"}]}）")
            }),
        }
    }
}

impl ApiaristView {
    /// 追加一行子任务（编辑区「加任务」按钮）。
    pub(crate) fn add_create_task(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.orch_create_draft
            .tasks
            .push(OrchTaskRow::new(window, cx));
        cx.notify();
    }

    /// 删除第 `idx` 行（越界即空操作；后续行前移，动态 selector 序号随之变化）。
    pub(crate) fn remove_create_task(&mut self, idx: usize) {
        if idx < self.orch_create_draft.tasks.len() {
            self.orch_create_draft.tasks.remove(idx);
        }
    }

    /// 切换第 `idx` 行的执行方式（llm → command → human → llm 循环，C5c）。
    pub(crate) fn toggle_create_task_kind(&mut self, idx: usize) {
        if let Some(row) = self.orch_create_draft.tasks.get_mut(idx) {
            row.kind = match row.kind.as_str() {
                "llm" => "command",
                "command" => "human",
                _ => "llm",
            }
            .to_string();
        }
    }

    /// 子任务编辑区：说明行 + 「加任务」按钮 + 各行。由 `create_panel` 调用。
    pub(crate) fn render_create_tasks(&self, view: &Entity<Self>) -> AnyElement {
        let add_view = view.clone();
        let mut col = div().flex().flex_col().gap_1().child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from("子任务（可选，随编排一并创建）")),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .id(sel::ORCH_TASK_ADD)
                        .debug_selector(|| sel::ORCH_TASK_ADD.to_string())
                        // F9：命中面加大 + 文案不折行（右缘安全间距属面板布局，
                        // 动它波及全部子元素，见走查汇总的已知差异记录）。
                        .whitespace_nowrap()
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(ACCENT))
                        .text_xs()
                        .text_color(rgb(ACCENT))
                        .cursor_pointer()
                        .on_click(move |_, window, cx| {
                            AppContext::update_entity(cx, &add_view, |this, cx| {
                                this.add_create_task(window, cx);
                            });
                        })
                        .child("加任务"),
                )
                .into_any(),
        );
        for (i, row) in self.orch_create_draft.tasks.iter().enumerate() {
            col = col.child(render_create_task_row(view, i, row));
        }
        col.into_any()
    }
}

/// 单行：主行（标题 / kind 切换钮 / model / command / 删除）+ 子行（依赖 / 角色，
/// C5c）+ ask 行（仅 kind=human，`orch_create_ask`）。kind 钮配色：llm 强调色、
/// human 琥珀（与 D8 作答语义同色）、command 中性。
fn render_create_task_row(view: &Entity<ApiaristView>, i: usize, row: &OrchTaskRow) -> AnyElement {
    let kind = row.kind.clone();
    let is_command = kind == "command";
    let kind_view = view.clone();
    let kind_btn = div()
        .id(format!("orch-task-row-kind-{i}"))
        .debug_selector(move || format!("orch-task-row-kind-{i}"))
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(match kind.as_str() {
            "llm" => ACCENT,
            "human" => WARN,
            _ => BORDER,
        }))
        .text_xs()
        .text_color(rgb(match kind.as_str() {
            "llm" => ACCENT,
            "human" => WARN,
            _ => MUTED,
        }))
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            AppContext::update_entity(cx, &kind_view, |this, cx| {
                this.toggle_create_task_kind(i);
                cx.notify();
            });
        })
        .child(SharedString::from(kind));
    let del_view = view.clone();
    let del_btn = div()
        .id(format!("orch-task-row-del-{i}"))
        .debug_selector(move || format!("orch-task-row-del-{i}"))
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(BORDER))
        .text_xs()
        .text_color(rgb(DANGER))
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            AppContext::update_entity(cx, &del_view, |this, cx| {
                this.remove_create_task(i);
                cx.notify();
            });
        })
        .child("删除");
    let mut row_div = div()
        .id(format!("orch-task-row-{i}"))
        .debug_selector(move || format!("orch-task-row-{i}"))
        .flex()
        .flex_row()
        .gap_1()
        .items_center()
        .child(
            div()
                .flex_1()
                .debug_selector(move || format!("orch-task-row-title-{i}"))
                .child(Input::new(&row.title)),
        )
        .child(kind_btn)
        .child(
            div()
                .flex_1()
                .debug_selector(move || format!("orch-task-row-model-{i}"))
                .child(Input::new(&row.model)),
        );
    if is_command {
        row_div = row_div.child(
            div()
                .flex_1()
                .debug_selector(move || format!("orch-task-row-command-{i}"))
                .child(Input::new(&row.command)),
        );
    }
    row_div = row_div.child(del_btn);
    // C5c 子行：依赖下标 / 角色键常显；kind=human 再追加 ask 行。
    let adv_row = div()
        .flex()
        .flex_row()
        .gap_1()
        .child(
            div()
                .flex_1()
                .debug_selector(move || format!("orch-task-row-deps-{i}"))
                .child(Input::new(&row.deps)),
        )
        .child(
            div()
                .flex_1()
                .debug_selector(move || format!("orch-task-row-role-{i}"))
                .child(Input::new(&row.role)),
        )
        .into_any();
    let mut col = div()
        .flex()
        .flex_col()
        .gap_1()
        .child(row_div.into_any())
        .child(adv_row);
    if row.kind == "human" {
        col = col.child(render_create_task_ask(i, row));
    }
    col.into_any()
}
