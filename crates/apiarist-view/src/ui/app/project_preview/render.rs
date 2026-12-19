//! 行业页「接入已有项目（只读预览）」面板。

use gpui_kit::component::button::Button;
use gpui_kit::component::input::Textarea;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::app::dir_dialog::DirPick;
use crate::ui::app::project_preview::PreviewPhase;
use crate::ui::*;

impl ApiaristView {
    pub(crate) fn render_ind_preview(&self, view: &Entity<Self>) -> AnyElement {
        let view = view.clone();
        let analyze_view = view.clone();
        let skip_view = view.clone();
        let history_view = view.clone();
        let mut column: Vec<AnyElement> = vec![
            div()
                .text_xs()
                .text_color(rgb(ACCENT))
                .child("接入已有项目（只读预览）")
                .into_any(),
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(SharedString::from(
                    "只读取下方明确列出的文件：不遍历目录、不登记项目，不自动发布。Git 历史仅在开启并勾选后保留为待复核，不作为执行依据。",
                ))
                .into_any(),
            self.dir_input_row(&view, DirPick::PreviewRoot),
            div()
                .child(Textarea::new(&self.preview.files).w_full().h(px(72.)))
                .into_any(),
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(SharedString::from(
                    "文件清单：每行一个相对路径（1–32 个，每个不超过 1 MiB 的 UTF-8 文本）",
                ))
                .into_any(),
            div()
                .child(
                    Button::new("ind-preview-history-toggle")
                        .debug_selector(|| "ind-preview-history-toggle".to_string())
                        .label(if self.preview.include_history {
                            "包含 Git 历史：开"
                        } else {
                            "包含 Git 历史：关"
                        })
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &history_view, |this, cx| {
                                this.toggle_preview_history(cx);
                            });
                        }),
                )
                .into_any(),
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(
                    Button::new("ind-preview-analyze")
                        .debug_selector(|| "ind-preview-analyze".to_string())
                        .label("开始只读分析")
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &analyze_view, |this, cx| {
                                this.start_project_preview(cx);
                            });
                        }),
                )
                .child(if matches!(
                    self.preview.flow.phase,
                    PreviewPhase::Analyzing
                        | PreviewPhase::Ready { .. }
                        | PreviewPhase::Rechecking
                        | PreviewPhase::Rechecked { .. }
                ) {
                    div()
                        .child(
                            Button::new("ind-preview-skip")
                                .debug_selector(|| "ind-preview-skip".to_string())
                                .label("跳过")
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &skip_view, |this, cx| {
                                        this.skip_project_preview(cx);
                                    });
                                }),
                        )
                        .into_any()
                } else {
                    div().into_any()
                })
                .into_any(),
        ];
        let status = self.preview_status();
        if let Some((text, tone)) = status {
            column.push(
                div()
                    .id("ind-preview-status")
                    .debug_selector(|| "ind-preview-status".to_string())
                    .text_xs()
                    .text_color(rgb(tone))
                    .child(SharedString::from(text))
                    .into_any(),
            );
        }
        column.extend(self.render_pending_history(&view));
        if let PreviewPhase::Ready {
            preview,
            selected,
            selected_history,
        } = &self.preview.flow.phase
        {
            for (index, source) in preview.sources().iter().enumerate() {
                let row_view = view.clone();
                let checked = selected.contains(&index);
                column.push(
                    div()
                        .id(format!("ind-preview-item-{}", index + 1))
                        .debug_selector(|| format!("ind-preview-item-{}", index + 1))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &row_view, |this, cx| {
                                this.toggle_preview_item(index, cx);
                            });
                        })
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(if checked { ACCENT } else { MUTED }))
                                .child(if checked { "☑" } else { "☐" }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(TEXT))
                                .child(SharedString::from(format!(
                                    "{}  {} 字节  {} 行",
                                    source.path, source.bytes, source.lines
                                ))),
                        )
                        .into_any(),
                );
            }
            if !preview.history().is_empty() {
                column.push(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(
                            "Git 历史（默认不勾选；仅进入待复核，不进入当前知识）",
                        ))
                        .into_any(),
                );
                for (index, item) in preview.history().iter().enumerate() {
                    let row_view = view.clone();
                    let checked = selected_history.contains(&index);
                    let short: String = item.commit.chars().take(10).collect();
                    column.push(
                        div()
                            .id(format!("ind-preview-history-{}", index + 1))
                            .debug_selector(|| format!("ind-preview-history-{}", index + 1))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &row_view, |this, cx| {
                                    this.toggle_preview_history_item(index, cx);
                                });
                            })
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(if checked { ACCENT } else { MUTED }))
                                    .child(if checked { "☑" } else { "☐" }),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(TEXT))
                                    .child(SharedString::from(format!(
                                        "H{} {short} {}",
                                        index + 1,
                                        item.subject
                                    ))),
                            )
                            .into_any(),
                    );
                }
            }
            let recheck_view = view.clone();
            let retain_view = view.clone();
            let publish_view = view.clone();
            column.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("ind-preview-recheck")
                            .debug_selector(|| "ind-preview-recheck".to_string())
                            .label("复核所选")
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &recheck_view, |this, cx| {
                                    this.recheck_preview_selected(cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("ind-preview-retain")
                            .debug_selector(|| "ind-preview-retain".to_string())
                            .label("仅保留所选历史")
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &retain_view, |this, cx| {
                                    this.retain_preview_history(cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("ind-preview-confirm")
                            .debug_selector(|| "ind-preview-confirm".to_string())
                            .label("保存当前资料并发布")
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &publish_view, |this, cx| {
                                    this.confirm_preview_publish(cx);
                                });
                            }),
                    )
                    .into_any(),
            );
        }
        div()
            .id("ind-preview")
            .debug_selector(|| "ind-preview".to_string())
            .flex()
            .flex_col()
            .gap_1()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .children(column)
            .into_any()
    }
}
