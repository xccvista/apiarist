//! 收件箱面板渲染（筛选 chips、条目行、页头）。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::Value;

use crate::ui::*;

impl ApiaristView {
    /// 收件箱：类型筛选 + 待决条目与裁定动作（需求 §11.1）。
    pub(crate) fn render_inbox(
        &mut self,
        view: &Entity<Self>,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = view.clone();
        let chips = self.inbox_filter_chips(&view);
        let rows = self.inbox_item_rows(&view);
        let header = self.inbox_header(&view);

        let mut body = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .p_4()
            .gap_3()
            .child(header)
            .child(div().flex().flex_row().flex_wrap().gap_1().children(chips));
        // 插槽 governance-drawer：插件贡献的只读治理视图。
        if let Some(extra) = self.render_contributed_views("governance-drawer") {
            body = body.child(extra);
        }
        body.child(
            div()
                .id("inbox-scroll")
                .debug_selector(|| "inbox-scroll".to_string())
                .flex()
                .flex_col()
                .flex_1()
                .min_h(px(0.))
                .gap_2()
                .overflow_y_scroll()
                .children(rows),
        )
        .into_any()
    }

    #[rustfmt::skip]
    fn inbox_filter_chips(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let mut chips: Vec<AnyElement> = Vec::new();
        let filters: [(&'static str, &'static str); 5] = [
            ("all", "全部"), ("risk", "需确认"), ("blocked", "已拦截"),
            ("notice", "提醒"), ("deferred", "已延期"),
        ];
        for (key, label) in filters {
            let active = self.inbox_filter == key;
            let fv = view.clone();
            chips.push(
                div().id(format!("inbox-filter-{key}")) .debug_selector(|| format!("inbox-filter-{key}")).px_2().py_1().rounded_full()
                    .border_1().border_color(rgb(if active { ACCENT } else { BORDER }))
                    .bg(rgb(if active { USER_BUBBLE } else { BG })).text_xs()
                    .text_color(rgb(if active { ACCENT } else { MUTED })).cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &fv, |this, cx| {
                            this.set_inbox_filter(key, cx);
                        });
                    })
                    .child(SharedString::from(label)).into_any(),
            );
        }
        // 容量触顶聚合卡片：存在 deferred 条目时显示条数；payload.size 可取到才求和。
        let deferred_items: Vec<&Value> = self.inbox_items.iter()
            .filter(|i| i["state"].as_str() == Some("deferred")).collect();
        if !deferred_items.is_empty() {
            let count = deferred_items.len();
            let mut size_sum: Option<f64> = None;
            for it in &deferred_items {
                if let Some(s) = it["payload"]["size"].as_f64() {
                    size_sum = Some(size_sum.unwrap_or(0.0) + s);
                }
            }
            let label = match size_sum {
                Some(s) => format!("已延期 {count} 条 · 约 {s} B"),
                None => format!("已延期 {count} 条"),
            };
            let cv = view.clone();
            chips.push(
                div().id("inbox-deferred-card") .debug_selector(|| "inbox-deferred-card".to_string()).px_3().py_1().rounded_md()
                    .border_1().border_color(rgb(WARN)).bg(rgb(PANEL)).text_xs()
                    .text_color(rgb(WARN)).cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &cv, |this, cx| {
                            this.set_inbox_filter("deferred", cx);
                        });
                    })
                    .child(SharedString::from(label)).into_any(),
            );
        }
        chips
    }

    #[rustfmt::skip]
    fn inbox_item_rows(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let mut rows: Vec<AnyElement> = Vec::new();
        for item in &self.inbox_items {
            let id = item["id"].as_str().unwrap_or("").to_string();
            let kind = item["kind"].as_str().unwrap_or("");
            let state = item["state"].as_str().unwrap_or("");
            let risk = item["risk"].as_str().unwrap_or("");
            // 批准流条目带目标信息：动作名 + 目标 id，便于批准前核对影响范围。
            let action = item["payload"]["action"].as_str().unwrap_or("");
            let target = match action {
                "asset.delete" => item["payload"]["assetId"].as_str().unwrap_or(""),
                "project.archive" => item["payload"]["projectId"].as_str().unwrap_or(""),
                "schedule.delete" | "schedule.disable" => {
                    item["payload"]["scheduleId"].as_str().unwrap_or("")
                }
                _ => "",
            };
            let meta = if action.is_empty() {
                format!("{} · {} · {}", risk, state,
                    item["project_id"].as_str().unwrap_or(""))
            } else {
                format!("{} · {} · {} · {} · {}", risk, state,
                    item["project_id"].as_str().unwrap_or(""), action, target)
            };
            let kind_color = match kind {
                "risk" => WARN, "blocked" => DANGER, _ => ACCENT,
            };
            let mut actions: Vec<AnyElement> = Vec::new();
            if state == "pending" {
                let specs: Vec<(&'static str, &'static str)> = match kind {
                    "risk" => vec![("approved", "批准"), ("rejected", "拒绝")],
                    "notice" => vec![("deferred", "延期 30 天"), ("resolved", "已处理")],
                    _ => vec![("resolved", "已阅")],
                };
                for (next, label) in specs {
                    let av = view.clone();
                    let aid = id.clone();
                    actions.push(
                        div().id(format!("inbox-{next}-{id}")) .debug_selector(|| format!("inbox-{next}-{id}")).px_2().py_1().rounded_md()
                            .border_1().border_color(rgb(BORDER)).text_xs()
                            .text_color(rgb(if next == "rejected" { WARN } else { ACCENT }))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                let aid = aid.clone();
                                AppContext::update_entity(cx, &av, |this, cx| {
                                    this.inbox_decide(aid.clone(), next, cx);
                                });
                            })
                            .child(SharedString::from(label)).into_any(),
                    );
                }
                if kind == "blocked" {
                    // D8：编排决策问题卡——「去作答」跳编排页打开同一答题面板，
                    // 与 task 行内入口共用 orchestration/task/answer（两入口等效）。
                    let ask_task = item["payload"]["taskId"].as_str().unwrap_or("").to_string();
                    if action == "orchestration.ask" && !ask_task.is_empty() {
                        let av = view.clone();
                        actions.push(
                            div().id(format!("inbox-answer-{id}")) .debug_selector(|| format!("inbox-answer-{id}")).px_2().py_1().rounded_md()
                                .border_1().border_color(rgb(WARN)).text_xs()
                                .text_color(rgb(WARN)).cursor_pointer()
                                .on_click(move |_, window, cx| {
                                    let at = ask_task.clone();
                                    AppContext::update_entity(cx, &av, |this, cx| {
                                        this.goto_task_answer(at.clone(), window, cx);
                                    });
                                })
                                .child(SharedString::from("去作答")).into_any(),
                        );
                    }
                    let sv = view.clone();
                    actions.push(
                        div().id(format!("inbox-audit-{id}")) .debug_selector(|| format!("inbox-audit-{id}")).px_2().py_1().rounded_md()
                            .border_1().border_color(rgb(BORDER)).text_xs()
                            .text_color(rgb(MUTED)).cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &sv, |this, cx| {
                                    this.set_view(shell::View::Audit, cx);
                                });
                            })
                            .child(SharedString::from("查看审计")).into_any(),
                    );
                }
            }
            rows.push(
                div().id(format!("inbox-item-{id}")) .debug_selector(|| format!("inbox-item-{id}")).flex().flex_col().gap_1().p_3()
                    .rounded_md().border_1().border_color(rgb(BORDER)).bg(rgb(PANEL))
                    .child(
                        div().flex().flex_row().items_center().gap_2()
                            .child(
                                div().px_1().rounded_sm().bg(rgb(kind_color)).text_xs()
                                    .text_color(rgb(BG)).child(SharedString::from(kind)),
                            )
                            .child(
                                div().text_sm().text_color(rgb(TEXT)).child(SharedString::from(
                                    item["title"].as_str().unwrap_or(""),
                                )),
                            )
                            .child(
                                div().text_xs().text_color(rgb(MUTED))
                                    .child(SharedString::from(meta)),
                            ),
                    )
                    .child(
                        div().text_xs().text_color(rgb(MUTED)).child(SharedString::from(
                            item["reason"].as_str().unwrap_or("（无说明）"),
                        )),
                    )
                    .child(div().flex().flex_row().flex_wrap().gap_1().children(actions))
                    .into_any(),
            );
        }
        if rows.is_empty() {
            rows.push(
                div().text_sm().text_color(rgb(MUTED)).child(SharedString::from(
                    "平台侧治理运行中；当前没有需要你决定的条目",
                )).into_any(),
            );
        }
        rows
    }

    #[rustfmt::skip]
    fn inbox_header(&self, view: &Entity<Self>) -> AnyElement {
        let mut header = div()
            .flex().flex_row().items_center().gap_3()
            .child(div().text_lg().text_color(rgb(TEXT))
                .child(SharedString::from("收件箱")))
            .child(div().text_xs().text_color(rgb(MUTED)).child(SharedString::from(format!(
                "待决 {} · 跨会话写入直接 blocked，破坏性操作需确认", self.inbox_pending
            ))));
        if self.inbox_pending > 0 {
            let bv = view.clone();
            header = header.child(
                div().id("inbox-batch-approve") .debug_selector(|| "inbox-batch-approve".to_string()).px_2().py_1().rounded_md()
                    .border_1().border_color(rgb(ACCENT)).text_xs()
                    .text_color(rgb(ACCENT)).cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &bv, |this, cx| {
                            this.inbox_decide_batch("approved", cx);
                        });
                    })
                    .child(SharedString::from("批量批准")),
            );
        }
        header.into_any()
    }
}
