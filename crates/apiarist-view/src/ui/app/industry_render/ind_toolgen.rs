use crate::ui::*;
use gpui_kit::component::button::Button;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::Value;

impl ApiaristView {
    pub(super) fn render_ind_toolgen_nodes(
        &self,
        view: &Entity<Self>,
        tools: &[Value],
        pack_id: String,
    ) -> Vec<AnyElement> {
        let view = view.clone();
        let mut tool_nodes: Vec<AnyElement> = Vec::new();
        if tools.is_empty() {
            tool_nodes.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from("本包尚未声明检查工具"))
                    .into_any(),
            );
        } else {
            for tool in tools.iter() {
                let tool_id = tool
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let name = tool
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("—")
                    .to_string();
                let command = tool
                    .get("command")
                    .and_then(|v| v.as_str())
                    .unwrap_or("—")
                    .to_string();
                let trial_view = view.clone();
                let trial_pack = pack_id.clone();
                let trial_tool = tool_id.clone();
                let submit_view = view.clone();
                let submit_pack = pack_id.clone();
                let submit_tool = tool_id.clone();
                tool_nodes.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(BORDER))
                        .bg(rgb(PANEL))
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(TEXT))
                                .child(SharedString::from(name)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(SharedString::from(command)),
                        )
                        .child(
                            div()
                                .flex()
                                .gap_2()
                                .child(
                                    Button::new(format!("ind-toolgen-trial-{tool_id}"))
                                        .debug_selector(|| format!("ind-toolgen-trial-{tool_id}"))
                                        .label("试跑")
                                        .on_click(move |_, _, cx| {
                                            AppContext::update_entity(
                                                cx,
                                                &trial_view,
                                                |this, cx| {
                                                    this.trial_toolgen(
                                                        trial_pack.clone(),
                                                        trial_tool.clone(),
                                                        cx,
                                                    );
                                                },
                                            );
                                        }),
                                )
                                .child(
                                    Button::new(format!("ind-toolgen-submit-{tool_id}"))
                                        .debug_selector(|| format!("ind-toolgen-submit-{tool_id}"))
                                        .label("提交")
                                        .on_click(move |_, _, cx| {
                                            AppContext::update_entity(
                                                cx,
                                                &submit_view,
                                                |this, cx| {
                                                    this.submit_toolgen(
                                                        submit_pack.clone(),
                                                        submit_tool.clone(),
                                                        cx,
                                                    );
                                                },
                                            );
                                        }),
                                ),
                        )
                        .into_any(),
                );
            }
        }
        tool_nodes
    }

    pub(super) fn render_ind_toolgen(&self, view: &Entity<Self>) -> AnyElement {
        let view = view.clone();
        let tools = self.toolgen_tools();
        let pack_id = self.ind_selected_pack.clone().unwrap_or_default();
        let tool_nodes = self.render_ind_toolgen_nodes(&view, &tools, pack_id.clone());
        let mut result_node: Option<AnyElement> = None;
        if let Some(result) = &self.ind_toolgen_result {
            result_node = Some(
                div()
                    .text_xs()
                    .text_color(rgb(TEXT))
                    .bg(rgb(PANEL))
                    .rounded_md()
                    .p_2()
                    .child(SharedString::from(result.clone()))
                    .into_any(),
            );
        }
        let preview_view = view.clone();
        let preview_pack = pack_id.clone();
        div()
            .id("ind-toolgen")
            .debug_selector(|| "ind-toolgen".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_2()
            .overflow_y_scroll()
            .child(
                div().flex().child(
                    Button::new("ind-toolgen-preview")
                        .debug_selector(|| "ind-toolgen-preview".to_string())
                        .label("预览")
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &preview_view, |this, cx| {
                                this.preview_toolgen(preview_pack.clone(), cx);
                            });
                        }),
                ),
            )
            .child({
                let check_view = view.clone();
                let (text, color) = match &self.sandbox_status {
                    None => ("沙箱：未预检".to_string(), MUTED),
                    Some(v) => {
                        let active = v["active"].as_bool().unwrap_or(false);
                        let os = v["os"].as_str().unwrap_or("");
                        let usable = v["mechanisms"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .filter(|m| m["available"].as_bool().unwrap_or(false))
                                    .count()
                            })
                            .unwrap_or(0);
                        (
                            format!(
                                "沙箱：{} · {} · 可用机制 {usable} 个｜{}",
                                os,
                                if active { "已启用" } else { "未启用" },
                                v["note"].as_str().unwrap_or("")
                            ),
                            if active { OK } else { WARN },
                        )
                    }
                };
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(color))
                            .child(SharedString::from(text)),
                    )
                    .child(
                        div()
                            .id("ind-sandbox-check")
                            .debug_selector(|| "ind-sandbox-check".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(ACCENT))
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &check_view, |this, cx| {
                                    this.check_sandbox(cx);
                                });
                            })
                            .child(SharedString::from("检查沙箱")),
                    )
            })
            .children(tool_nodes)
            .children(result_node.into_iter().collect::<Vec<_>>())
            .into_any()
    }
}
