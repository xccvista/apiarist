//! 编排页行内答题面板（台账 D8）：开合、选项切换、提交作答与面板渲染。
//!
//! 形态裁定：apiarist-view 无抽屉组件，答题面板仿「证据展开」做成 **task 行内联展开**；
//! 收件箱问题卡走「去作答」跳到编排页打开同一面板——两入口共用
//! `orchestration/task/answer`，判定权始终在内核（B5 前端只做预演提示）。

use gpui_kit::component::input::Input;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::{json, Value};

use crate::ui::test_selectors as sel;
use crate::ui::*;

use super::orch_ask::{ask_of, ask_options, confirm_gate, fmt_default_hint};

impl ApiaristView {
    /// 打开某决策任务的答题面板：清空上次选择与备注，避免跨任务串数据。
    pub(crate) fn open_task_answer(
        &mut self,
        task_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.orch_rows.ask_open = Some(task_id);
        self.orch_rows.ask_selected.clear();
        let note = self.orch_rows.ask_note.clone();
        cx.update_entity(&note, |st, st_cx| {
            st.set_value(String::new(), window, st_cx)
        });
        cx.notify();
        // F7：面板内联追加在 task 行末尾，行高增加后确认按钮被推出容器视口
        // （场景 25 实测 confirm y=1254 > 视口底 1064）。scroll_to_bottom 是
        // 「下一帧消费」的一次性标志，notify 之后置位，下一帧布局时把面板带进视口。
        self.orch_scroll.scroll_to_bottom();
    }

    /// 收件箱「去作答」：跳到编排页并打开该决策任务的答题面板。
    /// 切视图触发的刷新是异步的；面板状态先立住，数据到达后面板随任务行出现。
    pub(crate) fn goto_task_answer(
        &mut self,
        task_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.set_view(shell::View::Orchestration, cx);
        self.open_task_answer(task_id, window, cx);
    }

    /// 收起答题面板（选择清空；备注留在输入框里，下次打开时统一清）。
    pub(crate) fn close_task_answer(&mut self, cx: &mut Context<Self>) {
        self.orch_rows.ask_open = None;
        self.orch_rows.ask_selected.clear();
        cx.notify();
    }

    /// 切换选项：单选恒替换（点了新的就换），多选按点击顺序增删。
    pub(crate) fn toggle_ask_option(
        &mut self,
        option: String,
        multi: bool,
        cx: &mut Context<Self>,
    ) {
        if multi {
            match self
                .orch_rows
                .ask_selected
                .iter()
                .position(|o| *o == option)
            {
                Some(i) => {
                    self.orch_rows.ask_selected.remove(i);
                }
                None => self.orch_rows.ask_selected.push(option),
            }
        } else {
            self.orch_rows.ask_selected.clear();
            self.orch_rows.ask_selected.push(option);
        }
        cx.notify();
    }

    /// 提交作答：B5 前端预演不过只亮提示、**不发 RPC**（内核同样校验，是判定方）。
    /// 成功后收起面板、status 提示派生节点数，并重拉 tasks/events 重画（append-only）。
    pub(crate) fn submit_task_answer(&mut self, task_id: String, cx: &mut Context<Self>) {
        let Some(ask) = self
            .orch_tasks
            .iter()
            .find(|t| t["id"].as_str() == Some(task_id.as_str()))
            .and_then(ask_of)
        else {
            return;
        };
        if let Some(hint) = confirm_gate(ask, &self.orch_rows.ask_selected) {
            self.status = hint;
            cx.notify();
            return;
        }
        let choices = self.orch_rows.ask_selected.clone();
        let note = self.orch_rows.ask_note.read(cx).value().trim().to_string();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let mut params = json!({ "taskId": task_id, "choices": choices });
            if !note.is_empty() {
                params["note"] = Value::String(note);
            }
            let r = client.call("orchestration/task/answer", params).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        let n = v["taskIds"].as_array().map(|a| a.len()).unwrap_or(0);
                        this.orch_rows.ask_open = None;
                        this.orch_rows.ask_selected.clear();
                        this.status = format!("已作答 · 派生 {n} 个节点");
                        this.refresh_orchestration(cx);
                    }
                    Err(e) => this.status = format!("作答失败：{e}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 行内答题面板：问题 + 选项 chips + 超时提示 + 备注 + 确认/取消。
    /// 琥珀静态描边（WARN，无动画、无新颜色常量）；只挂在等待作答的那一行下面。
    pub(crate) fn render_task_answer_panel(
        &mut self,
        view: &Entity<Self>,
        t: &Value,
    ) -> AnyElement {
        let Some(ask) = ask_of(t) else {
            return div().into_any();
        };
        let multi = ask.get("multi").and_then(|v| v.as_bool()).unwrap_or(false);
        let question = ask.get("question").and_then(|v| v.as_str()).unwrap_or("");
        let selected = self.orch_rows.ask_selected.clone();
        let gate = confirm_gate(ask, &selected);

        let mut chips: Vec<AnyElement> = Vec::new();
        for (i, opt) in ask_options(ask).iter().enumerate() {
            let is_sel = selected.iter().any(|o| o == opt);
            let cv = view.clone();
            let opt_text = opt.clone();
            chips.push(
                div()
                    .id(format!("task-answer-opt-{i}"))
                    .debug_selector(move || format!("task-answer-opt-{i}"))
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if is_sel { WARN } else { BORDER }))
                    .bg(rgb(if is_sel { PANEL } else { BG }))
                    .text_xs()
                    .text_color(rgb(if is_sel { WARN } else { MUTED }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &cv, |this, cx| {
                            this.toggle_ask_option(opt_text.clone(), multi, cx);
                        });
                    })
                    .child(SharedString::from(if is_sel {
                        format!("✓ {opt}")
                    } else {
                        opt.clone()
                    }))
                    .into_any(),
            );
        }

        let confirm_view = view.clone();
        let confirm_id = t["id"].as_str().unwrap_or("").to_string();
        let confirm = div()
            .id(sel::ORCH_ASK_CONFIRM)
            .debug_selector(|| sel::ORCH_ASK_CONFIRM.to_string())
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(if gate.is_some() { BORDER } else { WARN }))
            .text_xs()
            .text_color(rgb(if gate.is_some() { MUTED } else { WARN }))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                AppContext::update_entity(cx, &confirm_view, |this, cx| {
                    this.submit_task_answer(confirm_id.clone(), cx);
                });
            })
            .child(SharedString::from("确认作答"))
            .into_any();
        let cancel_view = view.clone();
        let cancel = div()
            .id(sel::ORCH_ASK_CANCEL)
            .debug_selector(|| sel::ORCH_ASK_CANCEL.to_string())
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(BORDER))
            .text_xs()
            .text_color(rgb(MUTED))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                AppContext::update_entity(cx, &cancel_view, |this, cx| {
                    this.close_task_answer(cx);
                });
            })
            .child(SharedString::from("收起"))
            .into_any();

        div()
            .id(sel::ORCH_ASK_PANEL)
            .debug_selector(|| sel::ORCH_ASK_PANEL.to_string())
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .ml_8()
            .rounded_md()
            .border_1()
            .border_color(rgb(WARN))
            .child(
                div()
                    .id(sel::ORCH_ASK_QUESTION)
                    .debug_selector(|| sel::ORCH_ASK_QUESTION.to_string())
                    .text_sm()
                    .text_color(rgb(TEXT))
                    .child(SharedString::from(if multi {
                        format!("{question}（多选）")
                    } else {
                        question.to_string()
                    })),
            )
            .child(div().flex().flex_row().flex_wrap().gap_1().children(chips))
            .children(fmt_default_hint(ask).map(|hint| {
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(hint))
                    .into_any()
            }))
            .child(
                div()
                    .debug_selector(|| sel::ORCH_ASK_NOTE.to_string())
                    .child(Input::new(&self.orch_rows.ask_note)),
            )
            .children(gate.map(|hint| {
                div()
                    .id(sel::ORCH_ASK_HINT)
                    .debug_selector(|| sel::ORCH_ASK_HINT.to_string())
                    .text_xs()
                    .text_color(rgb(WARN))
                    .child(SharedString::from(hint))
                    .into_any()
            }))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .children(vec![confirm, cancel]),
            )
            .into_any()
    }
}
