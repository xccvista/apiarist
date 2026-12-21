//! 文档区渲染（tabs/body）与一级视图切换。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::app::doc_lines::{doc_line_rows, DOC_BODY_MAX_LINES};
use crate::ui::*;

impl ApiaristView {
    /// 渲染文档 tab 栏（会话区顶部）。
    pub(crate) fn render_doc_tabs(
        &mut self,
        view: &Entity<Self>,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        if self.doc.tabs.is_empty() {
            return div().into_any();
        }
        let mut nodes: Vec<AnyElement> = Vec::new();
        for id in self.doc.tabs.clone() {
            let active = self.doc.active.as_deref() == Some(id.as_str());
            let asset = self
                .assets
                .iter()
                .find(|a| a.get("id").and_then(|v| v.as_str()) == Some(id.as_str()));
            let label = asset
                .and_then(|a| a.get("name").or_else(|| a.get("title")))
                .and_then(|v| v.as_str())
                .unwrap_or(id.as_str())
                .to_string();
            let tv = view.clone();
            let close_id = id.clone();
            let close_view = view.clone();
            let tab_id = id.clone();
            nodes.push(
                div()
                    .id(format!("doc-tab-{id}"))
                    .debug_selector(|| format!("doc-tab-{id}"))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_1()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if active { ACCENT } else { BORDER }))
                    .bg(rgb(if active { USER_BUBBLE } else { BG }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &tv, |this, cx| {
                            this.activate_doc_tab(&tab_id, cx);
                            cx.notify();
                        });
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(if active { ACCENT } else { MUTED }))
                            .child(SharedString::from(label)),
                    )
                    .child(
                        div()
                            .id(format!("doc-tab-close-{id}"))
                            .debug_selector(|| format!("doc-tab-close-{id}"))
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &close_view, |this, cx| {
                                    this.close_doc_tab(&close_id, cx);
                                });
                            })
                            .child("×"),
                    )
                    .into_any(),
            );
        }
        div()
            .flex()
            .flex_row()
            .gap_1()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .children(nodes)
            .into_any()
    }

    /// 渲染当前激活文档 tab 的正文：文本预览或「文件已不存在」。
    pub(crate) fn render_doc_body(&mut self, _cx: &mut Context<Self>) -> AnyElement {
        let Some(id) = self.doc.active.clone() else {
            return div().into_any();
        };
        let asset = self
            .assets
            .iter()
            .find(|a| a.get("id").and_then(|v| v.as_str()) == Some(id.as_str()));
        let path = asset
            .and_then(|a| a.get("path").or_else(|| a.get("filePath")))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let exists = !path.is_empty() && std::path::Path::new(&path).exists();
        if !exists {
            return div()
                .p_4()
                .text_sm()
                .text_color(rgb(DANGER))
                .child("文件已不存在")
                .into_any();
        }
        let content = std::fs::read_to_string(&path).unwrap_or_else(|_| "（无法读取文件）".into());
        // #91：逐行渲染 + 行号（原型 4625 的 `no` / `lc` 两列）。文档可能很大，行数封顶
        // 后在末尾写清还剩多少行——截断必须看得见，不能悄悄少给。
        let (rows, truncated) = doc_line_rows(&content, DOC_BODY_MAX_LINES);
        let mut body = div().flex().flex_col().text_xs();
        for (no, text) in rows {
            body = body.child(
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
                            // 空行也要占一行高，否则整篇的行距会错位。
                            .child(SharedString::from(if text.is_empty() {
                                " ".to_string()
                            } else {
                                text
                            })),
                    ),
            );
        }
        if truncated {
            body = body.child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(format!(
                        "…已截断，仅显示前 {DOC_BODY_MAX_LINES} 行（共 {} 行）",
                        content.lines().count()
                    ))),
            );
        }
        div()
            .id("doc-body-scroll")
            .debug_selector(|| "doc-body-scroll".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scroll()
            .p_4()
            .child(body)
            .into_any()
    }

    /// 切换一级视图：只改内存状态，各视图自己的选中 / 滚动 / 草稿都保留。
    pub(crate) fn set_view(&mut self, view: shell::View, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.overlay.nav_more_open) {
            cx.notify();
        }
        if self.view != view {
            self.overlay.narrow_sessions_open = false;
            self.intake.reset();
            self.leave_preview_for(view);
            self.view = view;
            // 清掉上一视图残留的状态，目标视图随后按需覆写。
            self.status = "已切换视图".into();
            match view {
                shell::View::Orchestration => self.refresh_projects(cx),
                shell::View::Assets => self.refresh_assets(cx),
                shell::View::Knowledge => self.refresh_knowledge(cx),
                shell::View::Industry if self.ind_tab == "chain" => self.refresh_knowledge(cx),
                shell::View::Industry => self.refresh_industry(cx),
                shell::View::Inbox => self.refresh_inbox(cx),
                shell::View::Audit => self.refresh_audit(cx),
                shell::View::Capabilities => self.refresh_capabilities(cx),
                shell::View::Settings => {
                    self.refresh_settings(cx);
                    self.refresh_roles(cx);
                }
                // A10：模型页进页面不刷新会显示上一次（甚至启动时）的探活状态。
                shell::View::Models => self.refresh_models(cx),
                // 归档页的数据源就是内存里的 self.sessions（没有 refresh_archive）。
                shell::View::Archive => self.refresh_sessions(false, cx),
                _ => {}
            }
            cx.notify();
        }
    }
}
