use crate::ui::*;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

impl ApiaristView {
    pub(super) fn render_ind_pack_detail(&self, editor: AnyElement) -> AnyElement {
        let detail: AnyElement = match &self.ind_detail {
            Some(d) if !d["pack"].is_null() => {
                let rev = &d["revision"];
                let draft_data = &d["draft"]["data"];
                // 有草稿时展示草稿字段，字段编辑后能立即看到最新值。
                let data = if draft_data.is_null() {
                    &rev["data"]
                } else {
                    draft_data
                };
                let mut blocks: Vec<AnyElement> = Vec::new();
                for (title, key) in [
                    ("生命周期", "lifecycle"),
                    ("业务流程", "flows"),
                    ("检查工具", "checkers"),
                    ("证据类型", "evidence"),
                    ("阶段门", "gates"),
                ] {
                    let mut lines: Vec<AnyElement> = Vec::new();
                    for item in data[key].as_array().cloned().unwrap_or_default() {
                        // 列标签与注入给模型的 system 文案同源（apiarist_core::industry），
                        // 两边不能各渲染一套语义。
                        lines.push(
                            div()
                                .text_xs()
                                .text_color(rgb(TEXT))
                                .child(SharedString::from(apiarist_core::industry::join_decl_item(
                                    &item, key,
                                )))
                                .into_any(),
                        );
                    }
                    blocks.push(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(ACCENT))
                                    .child(SharedString::from(title)),
                            )
                            .children(lines)
                            .into_any(),
                    );
                }
                let artifact = &data["artifact"];
                let artifact_line = format!(
                    "格式 {} · 章节 {}",
                    artifact["format"].as_str().unwrap_or("—"),
                    artifact["sections"]
                        .as_array()
                        .map(|a| a
                            .iter()
                            .filter_map(|v| v.as_str())
                            .collect::<Vec<_>>()
                            .join(" / "))
                        .unwrap_or_default()
                );
                div()
                    .id("ind-detail")
                    .debug_selector(|| "ind-detail".to_string())
                    .w(px(400.))
                    .flex_shrink_0()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(PANEL))
                    .overflow_y_scroll()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from(format!(
                                "{} · rev {}",
                                d["pack"]["name"].as_str().unwrap_or(""),
                                d["pack"]["rev"].as_i64().unwrap_or(0)
                            ))),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(
                                data["summary"].as_str().unwrap_or("（未填写摘要）"),
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(artifact_line)),
                    )
                    .children(blocks)
                    .child(editor)
                    .into_any()
            }
            _ => div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(SharedString::from("选择一个行业包查看契约详情"))
                .into_any(),
        };
        detail
    }
}
