//! 审计面板渲染。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::*;

impl ApiaristView {
    /// 审计：动作筛选 + 事件表（需求 §11.3）。
    pub(crate) fn render_audit(
        &mut self,
        view: &Entity<Self>,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = view.clone();
        let filters: [(&'static str, &'static str); 8] = [
            ("all", "全部"),
            ("write", "写入"),
            ("asset", "资产"),
            ("knowledge", "知识"),
            ("industry", "行业包"),
            ("inbox", "收件箱"),
            ("permission", "授权"),
            ("mcp", "MCP"),
        ];
        let mut chips: Vec<AnyElement> = Vec::new();
        for (key, label) in filters {
            let active = self.audit_action == key;
            let fv = view.clone();
            chips.push(
                div()
                    .id(format!("audit-filter-{key}"))
                    .debug_selector(|| format!("audit-filter-{key}"))
                    .px_2()
                    .py_1()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(if active { ACCENT } else { BORDER }))
                    .bg(rgb(if active { USER_BUBBLE } else { BG }))
                    .text_xs()
                    .text_color(rgb(if active { ACCENT } else { MUTED }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &fv, |this, cx| {
                            this.set_audit_action(key, cx);
                        });
                    })
                    .child(SharedString::from(label))
                    .into_any(),
            );
        }

        let export_view = view.clone();
        chips.push(
            div()
                .id("audit-export")
                .debug_selector(|| "audit-export".to_string())
                .px_2()
                .py_1()
                .rounded_full()
                .border_1()
                .border_color(rgb(ACCENT))
                .bg(rgb(USER_BUBBLE))
                .text_xs()
                .text_color(rgb(ACCENT))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    AppContext::update_entity(cx, &export_view, |this, cx| {
                        this.export_audit(cx);
                    });
                })
                .child(SharedString::from("导出"))
                .into_any(),
        );
        let verify_view = view.clone();
        chips.push(
            div()
                .id("audit-verify")
                .debug_selector(|| "audit-verify".to_string())
                .px_2()
                .py_1()
                .rounded_full()
                .border_1()
                .border_color(rgb(OK))
                .bg(rgb(PANEL))
                .text_xs()
                .text_color(rgb(OK))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    AppContext::update_entity(cx, &verify_view, |this, cx| {
                        this.verify_audit(cx);
                    });
                })
                .child(SharedString::from("验证链"))
                .into_any(),
        );
        if let Some(v) = &self.audit_verify {
            let ok = v["ok"].as_bool().unwrap_or(false);
            chips.push(
                div()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .text_color(rgb(if ok { OK } else { DANGER }))
                    .child(SharedString::from(if ok {
                        format!("链完整 · {} 条", v["checked"].as_i64().unwrap_or(0))
                    } else {
                        format!(
                            "链断裂 · 首个坏事件 #{}",
                            v["brokenAt"].as_i64().unwrap_or(-1)
                        )
                    }))
                    .into_any(),
            );
        }

        let mut rows: Vec<AnyElement> = Vec::new();
        for e in &self.audit_events {
            let before = e["hash_before"].as_str().unwrap_or("—");
            let after = e["hash_after"].as_str().unwrap_or("—");
            rows.push(
                div()
                    .id(format!("audit-{}", e["id"].as_str().unwrap_or("")))
                    .debug_selector(|| format!("audit-{}", e["id"].as_str().unwrap_or("")))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(PANEL))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(ACCENT))
                                    .child(SharedString::from(e["action"].as_str().unwrap_or(""))),
                            )
                            .child(div().text_xs().text_color(rgb(MUTED)).child(
                                SharedString::from(format!(
                                    "{} · 会话 {} · 批准 {}",
                                    e["at"].as_i64().unwrap_or(0),
                                    e["session_id"].as_str().unwrap_or("—"),
                                    e["approval"].as_str().unwrap_or("—"),
                                )),
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(format!(
                                "路径 {} · hash {} → {}",
                                e["path"].as_str().unwrap_or("—"),
                                before,
                                after
                            ))),
                    )
                    .into_any(),
            );
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from("没有匹配的审计事件"))
                    .into_any(),
            );
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .p_4()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .text_lg()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from("改动审计")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(format!(
                                "共 {} 条 · 只追加 · 导出保留原始字段（apiarist audit export）",
                                self.audit_total
                            ))),
                    ),
            )
            .child(div().flex().flex_row().flex_wrap().gap_1().children(chips))
            .child(
                div()
                    .id("audit-scroll")
                    .debug_selector(|| "audit-scroll".to_string())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .gap_1()
                    .overflow_y_scroll()
                    .children(rows),
            )
            .into_any()
    }
}
