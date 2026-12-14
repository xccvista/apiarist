use crate::ui::*;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::Textarea;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

impl ApiaristView {
    pub(super) fn render_ind_breadcrumb(&self) -> String {
        let breadcrumb = self
            .projects
            .iter()
            .find(|p| p.id == self.active_project)
            .map(|p| {
                format!(
                    "{} · {} · rev {}",
                    p.industry.as_deref().unwrap_or("未绑定行业包"),
                    p.name,
                    p.industry_rev
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| "—".into())
                )
            })
            .unwrap_or_else(|| "未选择项目".into());
        breadcrumb
    }

    pub(super) fn render_ind_tabs(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let view = view.clone();
        let tabs: [(&'static str, &'static str); 5] = [
            ("base", "基座契约"),
            ("packs", "行业包"),
            ("instance", "项目实例"),
            ("chain", "需求链路"),
            ("toolgen", "检查工具"),
        ];
        let mut tab_nodes: Vec<AnyElement> = Vec::new();
        for (key, label) in tabs {
            let active = self.ind_tab == key;
            let tv = view.clone();
            tab_nodes.push(
                div()
                    .id(format!("ind-tab-{key}"))
                    .debug_selector(|| format!("ind-tab-{key}"))
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .border_1()
                    .border_color(rgb(if active { ACCENT } else { BORDER }))
                    .bg(rgb(if active { USER_BUBBLE } else { BG }))
                    .text_xs()
                    .text_color(rgb(if active { ACCENT } else { MUTED }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &tv, |this, cx| {
                            this.set_ind_tab(key, cx);
                            if key == "packs" {
                                this.load_industry_auto_follow(cx);
                            }
                        });
                    })
                    .child(SharedString::from(label))
                    .into_any(),
            );
        }
        tab_nodes
    }

    pub(super) fn render_ind_auto_follow(&self, view: &Entity<Self>) -> AnyElement {
        let view = view.clone();
        // 自动跟随修订开关（包详情）
        let af_view = view.clone();
        let af_on = self.ind_auto_follow;

        div()
            .id("ind-auto-follow")
            .debug_selector(|| "ind-auto-follow".to_string())
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(if af_on { ACCENT } else { BORDER }))
            .bg(rgb(if af_on { USER_BUBBLE } else { BG }))
            .cursor_pointer()
            .text_xs()
            .text_color(rgb(if af_on { ACCENT } else { MUTED }))
            .on_click(move |_, _, cx| {
                AppContext::update_entity(cx, &af_view, |this, cx| {
                    this.toggle_industry_auto_follow(cx);
                });
            })
            .child(if af_on {
                "自动跟随修订：开"
            } else {
                "自动跟随修订：关"
            })
            .into_any()
    }

    pub(super) fn render_ind_header(&self, view: &Entity<Self>) -> AnyElement {
        let view = view.clone();
        // 页头入口：导出 / 导入（预览 + 确认）/ 注册
        let export_view = view.clone();
        let preview_view = view.clone();
        let confirm_view = view.clone();
        let register_view = view.clone();
        let report_text = self
            .ind_import_report
            .as_ref()
            .map(|r| serde_json::to_string_pretty(r).unwrap_or_default())
            .unwrap_or_default();
        let header = div()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(
                        Button::new("ind-export")
                            .debug_selector(|| "ind-export".to_string())
                            .label("导出")
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &export_view, |this, cx| {
                                    this.industry_export(cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("ind-import-preview")
                            .debug_selector(|| "ind-import-preview".to_string())
                            .label("预览导入")
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &preview_view, |this, cx| {
                                    this.industry_import_preview(cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("ind-import-confirm")
                            .debug_selector(|| "ind-import-confirm".to_string())
                            .label("确认导入")
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &confirm_view, |this, cx| {
                                    this.industry_import_confirm(cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("ind-register")
                            .debug_selector(|| "ind-register".to_string())
                            .label("注册")
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &register_view, |this, cx| {
                                    this.industry_register(cx);
                                });
                            }),
                    ),
            )
            .child(Textarea::new(&self.ind_import_state).w_full().h(px(96.)))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(self.ind_import_status.clone())),
            )
            .children(if report_text.is_empty() {
                Vec::new()
            } else {
                vec![div()
                    .text_xs()
                    .text_color(rgb(TEXT))
                    .bg(rgb(PANEL))
                    .rounded_md()
                    .p_2()
                    .child(SharedString::from(report_text))
                    .into_any()]
            });
        header.into_any()
    }
}
