use crate::ui::*;
use gpui_kit::component::input::Input;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

impl ApiaristView {
    pub(super) fn render_ind_chain_summary(&self) -> String {
        let s = &self.kn_summary;
        let line = if s.is_null() {
            "正在读取需求链路…".to_string()
        } else {
            format!(
                "账本水位 seq {} · 源文档 {}（未派生 {}） · 生效快照 {} · 待裁定 {}",
                s["max_seq"].as_i64().unwrap_or(0),
                s["source_count"].as_i64().unwrap_or(0),
                s["dirty_count"].as_i64().unwrap_or(0),
                s["locked_count"].as_i64().unwrap_or(0),
                s["pending_count"].as_i64().unwrap_or(0),
            )
        };
        line
    }

    pub(super) fn render_ind_chain_rows(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let view = view.clone();
        let mut rows: Vec<AnyElement> = Vec::new();
        for sp in &self.kn_specs {
            let id = sp["id"].as_str().unwrap_or("").to_string();
            let active = id == self.kn_selected_spec;
            let sv = view.clone();
            let sid = id.clone();
            rows.push(
                div()
                    .id(format!("ind-chain-{id}"))
                    .debug_selector(|| format!("ind-chain-{id}"))
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if active { ACCENT } else { BORDER }))
                    .bg(rgb(if active { USER_BUBBLE } else { PANEL }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &sv, |this, cx| {
                            this.select_kn_spec(sid.clone(), cx);
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_between()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(TEXT))
                                    .child(SharedString::from(sp["name"].as_str().unwrap_or(""))),
                            )
                            .child(div().text_xs().text_color(rgb(MUTED)).child(
                                SharedString::from(format!(
                                            "源文档 {} · {}",
                                            sp["source_count"].as_i64().unwrap_or(0),
                                            sp["locked_seq"]
                                                .as_i64()
                                                .map(|n| format!("生效快照 seq {n}"))
                                                .unwrap_or_else(|| "无生效快照".into())
                                        )),
                            )),
                    )
                    .into_any(),
            );
        }
        rows
    }

    pub(super) fn render_ind_chain_req_form(&self, view: &Entity<Self>) -> AnyElement {
        let view = view.clone();
        let toggle_view = view.clone();
        let confirm_view = view.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .id("ind-req-add-toggle")
                    .debug_selector(|| "ind-req-add-toggle".to_string())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(ACCENT))
                    .text_xs()
                    .text_color(rgb(ACCENT))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &toggle_view, |this, cx| {
                            this.ind_req_open = !this.ind_req_open;
                            cx.notify();
                        });
                    })
                    .child(SharedString::from("新增需求条目")),
            )
            .children(if self.ind_req_open {
                vec![div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(Input::new(&self.ind_req_key))
                    .child(Input::new(&self.ind_req_title))
                    .child(Input::new(&self.ind_req_acceptance))
                    .child(
                        div()
                            .id("ind-req-add-confirm")
                            .debug_selector(|| "ind-req-add-confirm".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(ACCENT))
                            .text_xs()
                            .text_color(rgb(BG))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &confirm_view, |this, cx| {
                                    this.add_requirement(cx);
                                });
                            })
                            .child(SharedString::from("新增")),
                    )
                    .into_any()]
            } else {
                Vec::new()
            })
            .into_any()
    }

    pub(super) fn render_ind_chain(&self, view: &Entity<Self>) -> AnyElement {
        let view = view.clone();
        let line = self.render_ind_chain_summary();
        let rows = self.render_ind_chain_rows(&view);
        // 8 段链路投影：只展示内核投影，缺失段与失效引用显式标注。
        let projection = self.ind_chain.as_ref().filter(|p| {
            p["spec"]["id"] == self.kn_selected_spec
                && p["spec"]["project_id"] == self.active_project
        });
        let chain_note = if self.kn_selected_spec.is_empty() {
            "尚无需求 Spec：先在知识页创建需求后再查看链路。".to_string()
        } else if let Some(p) = projection {
            format!(
                "需求「{}」· 修订 {} · 待裁定 {} · 知识未决 {}",
                p["spec"]["name"].as_str().unwrap_or(""),
                p["revision"]["rev"]
                    .as_i64()
                    .map(|n| n.to_string())
                    .unwrap_or_else(|| "无".into()),
                p["pending"].as_i64().unwrap_or(0),
                p["knowledge_pending"].as_i64().unwrap_or(0),
            )
        } else {
            "正在读取 8 段链路投影…".to_string()
        };
        let segments = self.render_ind_chain_segments(&view, projection);
        div()
            .id("ind-chain")
            .debug_selector(|| "ind-chain".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_2()
            .overflow_y_scroll()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(line)),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(if projection.is_some() { TEXT } else { MUTED }))
                    .child(SharedString::from(chain_note)),
            )
            .child(self.render_ind_chain_req_form(&view))
            .children(rows)
            .child(self.source_list(&view))
            .children(segments)
            .into_any()
    }
}
