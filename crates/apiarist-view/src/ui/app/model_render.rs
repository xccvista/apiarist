//! 模型面板渲染。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::Value;

use crate::ui::*;

impl ApiaristView {
    /// 模型页：端点列表 + 探活按钮。
    pub(crate) fn render_models(
        &mut self,
        view: &Entity<Self>,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = view.clone();
        let mut rows: Vec<AnyElement> = Vec::new();
        if self.endpoints.is_empty() {
            rows.push(
                div()
                    .p_4()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child("（暂无模型端点）")
                    .into_any(),
            );
        }
        for (i, ep) in self.endpoints.iter().enumerate() {
            let raw = self.model_endpoints.get(i).cloned().unwrap_or(Value::Null);
            let base_url = raw
                .get("baseUrl")
                .or_else(|| raw.get("base_url"))
                .and_then(|x| x.as_str())
                .unwrap_or("—")
                .to_string();
            let check = self.model_checks.get(&ep.id).cloned().unwrap_or_default();
            let status_text = if check.checking {
                "探测中".to_string()
            } else if let Some(online) = check.online {
                if online {
                    "在线".to_string()
                } else {
                    "离线".to_string()
                }
            } else {
                "—".to_string()
            };
            let latency_text = check
                .latency_ms
                .map(|ms| format!("{ms} ms"))
                .unwrap_or_else(|| "—".to_string());
            let models_text = if ep.models.is_empty() {
                "—".to_string()
            } else {
                ep.models.join(", ")
            };
            let id = ep.id.clone();
            let check_id = id.clone();
            let check_view = view.clone();
            let checking = check.checking;
            let row =
                div()
                    .id(format!("model-row-{id}"))
                    .debug_selector(|| format!("model-row-{id}"))
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_3()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::BOLD)
                                    .child(SharedString::from(ep.id.clone())),
                            )
                            .child(div().text_xs().text_color(rgb(MUTED)).child(
                                SharedString::from(if ep.is_default { "默认" } else { "" }),
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(format!("base_url: {base_url}"))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .child(SharedString::from(format!("models: {models_text}"))),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(if check.online == Some(true) {
                                        ACCENT
                                    } else if check.online == Some(false) {
                                        WARN
                                    } else {
                                        MUTED
                                    }))
                                    .child(SharedString::from(format!(
                                        "{status_text} · {latency_text}"
                                    ))),
                            )
                            .child(
                                div()
                                    .id(format!("model-check-{id}"))
                                    .debug_selector(|| format!("model-check-{id}"))
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgb(BORDER))
                                    .cursor_pointer()
                                    .text_xs()
                                    .on_click(move |_, _, cx| {
                                        if !checking {
                                            AppContext::update_entity(
                                                cx,
                                                &check_view,
                                                |this, cx| {
                                                    this.check_endpoint(check_id.clone(), cx);
                                                },
                                            );
                                        }
                                    })
                                    .child(SharedString::from(if checking {
                                        "探测中…"
                                    } else {
                                        "探活"
                                    })),
                            ),
                    );
            rows.push(row.into_any());
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .overflow_hidden()
            .bg(rgb(BG))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .p_3()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .child("模型"),
                    )
                    .child(
                        div()
                            .id("apiarist-models-refresh")
                            .debug_selector(|| "apiarist-models-refresh".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .cursor_pointer()
                            .text_xs()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &view, |this, cx| {
                                    this.refresh_models(cx);
                                });
                            })
                            .child("刷新"),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .overflow_hidden()
                    .children(rows),
            )
            .into_any()
    }
}
