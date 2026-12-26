//! 项目级页面栏渲染（V2-03 / O25）。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::test_selectors as sel;
use crate::ui::*;
use crate::view_state::PageKind;

impl ApiaristView {
    /// 项目栏下方页面栏：固定工作台 + 文件页标签 + 未保存关闭确认条。
    pub(crate) fn render_page_bar(&mut self, view: &Entity<Self>) -> AnyElement {
        let project = self.active_project.clone();
        let snapshot = self.pages.snapshot(&project);
        let active = snapshot.active_page.clone();
        let ws_active = active == WORKSPACE_ID;
        let ws_view = view.clone();
        let mut tabs: Vec<AnyElement> = Vec::new();
        tabs.push(
            div()
                .id(sel::PAGE_TAB_WORKSPACE)
                .debug_selector(|| sel::PAGE_TAB_WORKSPACE.to_string())
                .flex_shrink_0()
                .px_2()
                .py_0()
                .rounded_md()
                .border_1()
                .border_color(rgb(if ws_active { ACCENT } else { BORDER }))
                .bg(rgb(if ws_active { USER_BUBBLE } else { BG }))
                .cursor_pointer()
                .text_xs()
                .text_color(rgb(if ws_active { ACCENT } else { MUTED }))
                .on_click(move |_, _, cx| {
                    AppContext::update_entity(cx, &ws_view, |this, cx| {
                        this.page_activate(WORKSPACE_ID.to_string(), cx);
                    });
                })
                .child("工作台")
                .into_any(),
        );
        for page in &snapshot.pages {
            if !matches!(page.kind, PageKind::File) {
                continue;
            }
            let Some(asset_id) = page.asset_id.clone() else {
                continue;
            };
            let tab_active = active == page.id;
            let label = self
                .assets
                .iter()
                .find(|a| a.get("id").and_then(|v| v.as_str()) == Some(asset_id.as_str()))
                .and_then(|a| a.get("name").or_else(|| a.get("title")))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| {
                    if page.path.is_empty() {
                        None
                    } else {
                        Some(page.path.clone())
                    }
                })
                .unwrap_or_else(|| asset_id.clone());
            let tab_view = view.clone();
            let tab_page_id = page.id.clone();
            let tab_selector = format!("page-tab-file-{asset_id}");
            let close_view = view.clone();
            let close_asset = asset_id.clone();
            let close_sel_asset = asset_id.clone();
            tabs.push(
                div()
                    .id(tab_selector.clone())
                    .debug_selector(move || tab_selector.clone())
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_0()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if tab_active { ACCENT } else { BORDER }))
                    .bg(rgb(if tab_active { USER_BUBBLE } else { BG }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &tab_view, |this, cx| {
                            this.page_activate(tab_page_id.clone(), cx);
                        });
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(if tab_active { ACCENT } else { MUTED }))
                            .child(SharedString::from(label)),
                    )
                    .child(
                        div()
                            .id(format!("page-tab-close-{asset_id}"))
                            .debug_selector(move || format!("page-tab-close-{close_sel_asset}"))
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .on_mouse_down(gpui_kit::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation()
                            })
                            .on_click(move |_, _, cx| {
                                let file_page = format!("{FILE_ID_PREFIX}{close_asset}");
                                AppContext::update_entity(cx, &close_view, |this, cx| {
                                    this.page_request_close(file_page.clone(), cx);
                                });
                            })
                            .child("×"),
                    )
                    .into_any(),
            );
        }
        let confirm = self.pages.close_confirm.clone().map(|_pending| {
            let keep_view = view.clone();
            let discard_view = view.clone();
            div()
                .id(sel::PAGE_CLOSE_CONFIRM)
                .debug_selector(|| sel::PAGE_CLOSE_CONFIRM.to_string())
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .px_2()
                .py_0()
                .rounded_md()
                .border_1()
                .border_color(rgb(WARN))
                .text_xs()
                .text_color(rgb(TEXT))
                .child("该页有未保存修改，关闭将丢弃")
                .child(
                    div()
                        .id(sel::PAGE_CLOSE_CONFIRM_KEEP)
                        .debug_selector(|| sel::PAGE_CLOSE_CONFIRM_KEEP.to_string())
                        .cursor_pointer()
                        .text_xs()
                        .text_color(rgb(ACCENT))
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &keep_view, |this, cx| {
                                this.page_close_confirm_keep(cx);
                            });
                        })
                        .child("继续编辑"),
                )
                .child(
                    div()
                        .id(sel::PAGE_CLOSE_CONFIRM_DISCARD)
                        .debug_selector(|| sel::PAGE_CLOSE_CONFIRM_DISCARD.to_string())
                        .cursor_pointer()
                        .text_xs()
                        .text_color(rgb(DANGER))
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &discard_view, |this, cx| {
                                this.page_close_confirm_discard(cx);
                            });
                        })
                        .child("放弃并关闭"),
                )
                .into_any()
        });
        let mut bar = div()
            .id(sel::PAGE_BAR)
            .debug_selector(|| sel::PAGE_BAR.to_string())
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .w_full()
            .flex_shrink_0()
            .overflow_x_hidden()
            .px_2()
            .py_0()
            .border_b_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .children(tabs);
        if let Some(c) = confirm {
            bar = bar.child(c);
        }
        bar.into_any()
    }
}
