use crate::ui::*;
use gpui_kit::component::input::Input;
use gpui_kit::InteractiveElement;

impl ApiaristView {
    pub(super) fn render_kn_spec(&self, view: &Entity<Self>, tab_bar: AnyElement) -> AnyElement {
        let view = view.clone();
        let mut new_spec_bar: Vec<AnyElement> = Vec::new();
        {
            let toggle_view = view.clone();
            new_spec_bar.push(
                div()
                    .id("kn-new-spec")
                    .debug_selector(|| "kn-new-spec".to_string())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(ACCENT))
                    .bg(rgb(USER_BUBBLE))
                    .text_xs()
                    .text_color(rgb(ACCENT))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &toggle_view, |this, cx| {
                            this.kn_new_spec_open = !this.kn_new_spec_open;
                            cx.notify();
                        });
                    })
                    .child(SharedString::from("新建需求"))
                    .into_any(),
            );
        }
        if self.kn_new_spec_open {
            let confirm_view = view.clone();
            new_spec_bar.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().flex_1().child(Input::new(&self.kn_new_spec_name)))
                    .child(
                        div()
                            .id("kn-new-spec-confirm")
                            .debug_selector(|| "kn-new-spec-confirm".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(ACCENT))
                            .text_xs()
                            .text_color(rgb(BG))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &confirm_view, |this, cx| {
                                    this.create_spec(cx);
                                });
                            })
                            .child(SharedString::from("创建")),
                    )
                    .into_any(),
            );
        }
        let mut rows: Vec<AnyElement> = Vec::new();
        for sp in &self.kn_spec_list {
            let id = sp["id"].as_str().unwrap_or("").to_string();
            let title = sp["name"]
                .as_str()
                .or_else(|| sp["title"].as_str())
                .unwrap_or("")
                .to_string();
            let rev = sp["revision"]["rev"]
                .as_i64()
                .or_else(|| sp["rev"].as_i64())
                .map(|n| n.to_string())
                .unwrap_or_else(|| "—".into());
            let status = sp["status"].as_str().unwrap_or("—").to_string();
            let active = id == self.kn_selected_spec;
            let sv = view.clone();
            let sid = id.clone();
            rows.push(
                div()
                    .id(format!("kn-spec-list-{id}"))
                    .debug_selector(|| format!("kn-spec-list-{id}"))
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
                                    .child(SharedString::from(title)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child(SharedString::from(format!("修订 {rev} · {status}"))),
                            ),
                    )
                    .into_any(),
            );
        }
        if rows.is_empty() {
            rows.push(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from("本项目尚无 Spec"))
                    .into_any(),
            );
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .child(tab_bar)
            .child(div().flex().flex_col().gap_2().p_3().children(new_spec_bar))
            .child(div().flex().flex_col().gap_2().p_3().children(rows))
            .into_any()
    }
}
