//! 编排 scope 参数面板与混沌实验面板。

use gpui_kit::component::button::Button;
use gpui_kit::component::input::Input;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::*;

impl ApiaristView {
    /// 只读参数坞：展示当前选中 scope 的 max_tasks / concurrency / budget。
    /// 内核没有 scope/update，参数只能在创建时设定；需要编辑时给出「需重建编排」文案。
    pub(crate) fn render_scope_params(&self, view: &Entity<Self>) -> AnyElement {
        let selected = self.orch_selected_scope.as_ref().and_then(|id| {
            self.orch_scopes
                .iter()
                .find(|s| s.get("id").and_then(|v| v.as_str()) == Some(id.as_str()))
        });
        let Some(scope) = selected else {
            return div()
                .text_sm()
                .text_color(rgb(MUTED))
                .child(SharedString::from(
                    "（未选中 scope；点击 scope 卡片查看只读参数）",
                ))
                .into_any();
        };
        let max_tasks = scope.get("max_tasks").and_then(|v| v.as_i64()).unwrap_or(0);
        let concurrency = scope
            .get("concurrency")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let budget = scope["budget"]["budgetMs"].as_i64().unwrap_or(0);
        let scope_id = scope.get("id").and_then(|v| v.as_str()).unwrap_or("");
        let task_count = self
            .orch_tasks
            .iter()
            .filter(|t| t.get("scopeId").and_then(|v| v.as_str()) == Some(scope_id))
            .count();
        let near_limit = max_tasks > 0 && (task_count as i64) * 10 >= max_tasks * 8;
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(
            div()
                .text_sm()
                .text_color(rgb(TEXT))
                .child(SharedString::from(format!("max_tasks：{max_tasks}")))
                .into_any(),
        );
        rows.push(
            div()
                .text_sm()
                .text_color(rgb(TEXT))
                .child(SharedString::from(format!("concurrency：{concurrency}")))
                .into_any(),
        );
        rows.push(
            div()
                .text_sm()
                .text_color(rgb(TEXT))
                .child(SharedString::from(format!("budget：{budget}")))
                .into_any(),
        );
        rows.push(
            div()
                .text_sm()
                .text_color(rgb(MUTED))
                .child(SharedString::from(format!(
                    "任务数：{task_count} / {max_tasks}"
                )))
                .into_any(),
        );
        if near_limit {
            rows.push(
                div()
                    .text_sm()
                    .text_color(rgb(WARN))
                    .child(SharedString::from("接近上限"))
                    .into_any(),
            );
        }
        let apply_view = view.clone();
        let apply_scope_id = scope_id.to_string();
        rows.push(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .pt_1()
                .border_t_1()
                .border_color(rgb(BORDER))
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(
                            "调整上限（留空则不改；仅运行中/已暂停可改）",
                        )),
                )
                .child(div().w_full().child(Input::new(&self.orch_edit_max_tasks)))
                .child(
                    div()
                        .w_full()
                        .child(Input::new(&self.orch_edit_concurrency)),
                )
                .child(div().w_full().child(Input::new(&self.orch_edit_budget_ms)))
                .child(
                    div()
                        .id("orch-params-apply")
                        .debug_selector(|| "orch-params-apply".to_string())
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(ACCENT))
                        .cursor_pointer()
                        .text_xs()
                        .text_color(rgb(ACCENT))
                        .child(SharedString::from("应用参数"))
                        .on_click(move |_, _, cx| {
                            let v = apply_view.clone();
                            let sid = apply_scope_id.clone();
                            AppContext::update_entity(cx, &v, move |this, cx| {
                                this.update_scope_params(sid.clone(), cx);
                            });
                        }),
                )
                .into_any(),
        );
        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .children(rows)
            .into_any()
    }

    /// 危险操作区：混沌注入 / 回放面板。
    pub(crate) fn render_chaos_panel(&mut self, view: &Entity<Self>) -> AnyElement {
        let inject_view = view.clone();
        let replay_view = view.clone();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .rounded_md()
            .border_1()
            .border_color(rgb(DANGER))
            .bg(rgb(PANEL))
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::BOLD)
                    .text_color(rgb(DANGER))
                    .child(SharedString::from("危险操作 · 混沌注入")),
            )
            .child(Input::new(&self.chaos_kind).w_full())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        Button::new("chaos-inject")
                            .debug_selector(|| "chaos-inject".to_string())
                            .label("注入")
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &inject_view, |this, cx| {
                                    this.run_chaos(cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("chaos-replay")
                            .debug_selector(|| "chaos-replay".to_string())
                            .label("回放")
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &replay_view, |this, cx| {
                                    this.run_chaos_replay(cx);
                                });
                            }),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(self.chaos_result.clone())),
            )
            .into_any()
    }
}
