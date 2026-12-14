use crate::ui::*;
use gpui_kit::InteractiveElement;

impl ApiaristView {
    pub(super) fn render_kn_tab_bar(&self, view: &Entity<Self>) -> AnyElement {
        let view = view.clone();
        // 页签栏：概览 / Spec
        let mut tab_nodes: Vec<AnyElement> = Vec::new();
        for (key, label) in [("overview", "概览"), ("spec", "Spec")] {
            let active = self.kn_tab == key;
            let tv = view.clone();
            let tk = key.to_string();
            tab_nodes.push(
                div()
                    .id(format!("kn-tab-{key}"))
                    .debug_selector(|| format!("kn-tab-{key}"))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if active { ACCENT } else { BORDER }))
                    .bg(rgb(if active { USER_BUBBLE } else { BG }))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(if active { ACCENT } else { MUTED }))
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &tv, |this, cx| {
                            this.select_kn_tab(tk.clone(), cx);
                        });
                    })
                    .child(SharedString::from(label))
                    .into_any(),
            );
        }
        let tab_bar = div()
            .flex()
            .flex_row()
            .gap_2()
            .px_3()
            .py_2()
            .border_b_1()
            .border_color(rgb(BORDER))
            .children(tab_nodes);
        tab_bar.into_any()
    }

    pub(super) fn render_kn_project_chips(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let view = view.clone();
        let mut project_chips: Vec<AnyElement> = Vec::new();
        for p in &self.projects {
            let active = p.id == self.active_project;
            let pid = p.id.clone();
            let chip_view = view.clone();
            project_chips.push(
                div()
                    .id(format!("kn-project-{}", p.id))
                    .debug_selector(|| format!("kn-project-{}", p.id))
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
                        AppContext::update_entity(cx, &chip_view, |this, cx| {
                            this.select_project(pid.clone(), cx);
                        });
                    })
                    .child(SharedString::from(format!(
                        "{} · {} 会话",
                        p.name, p.session_count
                    )))
                    .into_any(),
            );
        }
        project_chips
    }

    pub(super) fn render_kn_summary(&self) -> Vec<AnyElement> {
        let s = &self.kn_summary;
        let max_seq = s["max_seq"].as_i64().unwrap_or(0);
        let source_count = s["source_count"].as_i64().unwrap_or(0);
        let dirty_count = s["dirty_count"].as_i64().unwrap_or(0);
        let locked_count = s["locked_count"].as_i64().unwrap_or(0);
        let revoked_count = s["revoked_count"].as_i64().unwrap_or(0);
        let pending_count = s["pending_count"].as_i64().unwrap_or(0);

        let source_note = if dirty_count > 0 {
            format!("{dirty_count} 处未派生改动")
        } else {
            "0 处未派生改动 · 可继续编辑".to_string()
        };
        let locked_note = if locked_count > 0 {
            format!("生效中的只读快照 · 最高 seq {max_seq}")
        } else {
            "当前没有生效的快照".to_string()
        };

        vec![
            // 卡 1：源文档
            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(rgb(BORDER))
                .bg(rgb(PANEL))
                .child(
                    div()
                        .text_lg()
                        .text_color(rgb(if dirty_count > 0 { WARN } else { OK }))
                        .child(SharedString::from(format!("{source_count} 份"))),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(source_note)),
                )
                .into_any(),
            // 卡 2：生效快照
            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(rgb(BORDER))
                .bg(rgb(PANEL))
                .child(
                    div()
                        .text_lg()
                        .text_color(rgb(ACCENT))
                        .child(SharedString::from(format!("{locked_count} 个"))),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(locked_note)),
                )
                .into_any(),
            // 卡 3：待裁定
            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(rgb(BORDER))
                .bg(rgb(PANEL))
                .child(
                    div()
                        .text_lg()
                        .text_color(rgb(if pending_count > 0 { WARN } else { OK }))
                        .child(SharedString::from(format!("{pending_count} 项"))),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from("待裁定的 claim / unknown")),
                )
                .into_any(),
            // 卡 4：已撤销
            div()
                .flex()
                .flex_col()
                .gap_1()
                .p_3()
                .rounded_md()
                .border_1()
                .border_color(rgb(BORDER))
                .bg(rgb(PANEL))
                .child(
                    div()
                        .text_lg()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(format!("{revoked_count} 次"))),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from("已撤销快照 · 历史全部保留")),
                )
                .into_any(),
        ]
    }

    pub(super) fn render_kn_spec_chips(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let view = view.clone();
        let mut spec_chips: Vec<AnyElement> = Vec::new();
        for sp in &self.kn_specs {
            let id = sp["id"].as_str().unwrap_or("").to_string();
            let active = id == self.kn_selected_spec;
            let chip_view = view.clone();
            let chip_id = id.clone();
            let seq = sp["locked_seq"]
                .as_i64()
                .map(|n| format!("seq {n}"))
                .unwrap_or_else(|| "无生效快照".into());
            spec_chips.push(
                div()
                    .id(format!("kn-spec-{id}"))
                    .debug_selector(|| format!("kn-spec-{id}"))
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(if active { ACCENT } else { BORDER }))
                    .bg(rgb(if active { USER_BUBBLE } else { BG }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &chip_view, |this, cx| {
                            this.select_kn_spec(chip_id.clone(), cx);
                        });
                    })
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from(
                                sp["name"].as_str().unwrap_or("").to_string(),
                            )),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(format!(
                                "{seq} · 未派生 {} · 待裁定 {} · 撤销 {} 次",
                                sp["dirty_count"].as_i64().unwrap_or(0),
                                sp["pending_count"].as_i64().unwrap_or(0),
                                sp["revoked_count"].as_i64().unwrap_or(0)
                            ))),
                    )
                    .into_any(),
            );
        }
        if spec_chips.is_empty() {
            spec_chips.push(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(
                        "该项目还没有需求 Spec，用上方「新建需求」创建",
                    ))
                    .into_any(),
            );
        }
        spec_chips
    }
}
