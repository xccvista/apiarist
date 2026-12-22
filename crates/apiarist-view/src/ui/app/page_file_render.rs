//! 文件页只读正文渲染（V2-03 / O25）。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::app::doc_lines::{doc_line_rows, DOC_BODY_MAX_LINES};
use crate::ui::test_selectors as sel;
use crate::ui::*;

impl ApiaristView {
    /// 激活页为文件页时的只读正文：`asset/read` 缓存逐行渲染，不直接读盘。
    pub(crate) fn render_page_file_body(&mut self, view: &Entity<Self>) -> AnyElement {
        let project = self.active_project.clone();
        let Some(asset) = self.pages.active_file_asset(&project) else {
            return div().into_any();
        };
        let body_node = if let Some(err) = self.pages.error(&project, &asset).map(str::to_string) {
            let close_view = view.clone();
            let close_asset = asset.clone();
            let err_sel = format!("page-file-error-{asset}");
            let close_sel_asset = asset.clone();
            div()
                .id(format!("page-file-error-box-{asset}"))
                .debug_selector(move || err_sel.clone())
                .flex()
                .flex_col()
                .items_start()
                .gap_2()
                .p_4()
                .text_sm()
                .text_color(rgb(DANGER))
                .child(SharedString::from(err))
                .child(
                    div()
                        .id(format!("page-file-error-close-{asset}"))
                        .debug_selector(move || format!("page-file-error-close-{close_sel_asset}"))
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(BORDER))
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            let page_id = format!("{FILE_ID_PREFIX}{close_asset}");
                            AppContext::update_entity(cx, &close_view, |this, cx| {
                                this.page_request_close(page_id.clone(), cx);
                            });
                        })
                        .child("关闭"),
                )
                .into_any()
        } else if let Some(body) = self.pages.body(&project, &asset).cloned() {
            let (rows, truncated) = doc_line_rows(&body.content, DOC_BODY_MAX_LINES);
            let mut list = div().flex().flex_col().text_xs();
            for (no, text) in rows {
                list = list.child(
                    div()
                        .flex()
                        .flex_row()
                        .gap_2()
                        .child(
                            div()
                                .w(px(44.))
                                .text_right()
                                .text_color(rgb(MUTED))
                                .child(SharedString::from(no.to_string())),
                        )
                        .child(
                            div()
                                .text_color(rgb(TEXT))
                                .child(SharedString::from(if text.is_empty() {
                                    " ".to_string()
                                } else {
                                    text
                                })),
                        ),
                );
            }
            if truncated {
                list = list.child(
                    div()
                        .pt_2()
                        .text_xs()
                        .text_color(rgb(WARN))
                        .child(SharedString::from(format!(
                            "仅显示前 {DOC_BODY_MAX_LINES} 行，其余已截断"
                        ))),
                );
            }
            let title = if body.path.is_empty() {
                asset.clone()
            } else {
                body.path.clone()
            };
            div()
                .flex()
                .flex_col()
                .gap_2()
                .flex_1()
                .min_h(px(0.))
                .p_4()
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(title)),
                )
                .child(list)
                .into_any()
        } else {
            div()
                .p_4()
                .text_sm()
                .text_color(rgb(MUTED))
                .child("读取中…")
                .into_any()
        };
        div()
            .id(sel::PAGE_FILE_BODY)
            .debug_selector(|| sel::PAGE_FILE_BODY.to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .overflow_y_scroll()
            .child(body_node)
            .into_any()
    }
}