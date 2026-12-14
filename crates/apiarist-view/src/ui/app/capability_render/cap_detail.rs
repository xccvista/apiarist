//! 能力中心详情面板。

use gpui_kit::component::input::Textarea;

use crate::ui::*;

impl ApiaristView {
    #[rustfmt::skip]
    pub(super) fn cap_detail(&self, view: &Entity<Self>) -> AnyElement {
        let detail: AnyElement = match &self.cap_detail {
            Some(d) => {
                let cap = &d["capability"];
                let manifest = serde_json::to_string_pretty(&d["manifest"]).unwrap_or_else(|_| "（无 manifest）".into());
                let (k, i) = self.cap_selected.clone().unwrap_or_default();
                let av = view.clone();
                let ev = view.clone();
                let sv = view.clone();
                let manifest_for_edit = manifest.clone();
                let activate = div().id("cap-activate") .debug_selector(|| "cap-activate".to_string()).px_2().py_1().rounded_md().bg(rgb(ACCENT)).text_xs().text_color(rgb(BG)).cursor_pointer()
                    .on_click(move |_, _, cx| {
                        let (k, i) = (k.clone(), i.clone());
                        AppContext::update_entity(cx, &av, |this, cx| {
                            this.select_capability(k.clone(), i.clone(), true, cx);
                        });
                    })
                    .child(SharedString::from("激活并读取完整文本"));
                div().id("cap-detail-panel") .debug_selector(|| "cap-detail-panel".to_string()).w(px(420.)).flex_shrink_0().flex().flex_col().gap_2().p_3().rounded_md().border_1()
                    .border_color(rgb(BORDER)).bg(rgb(PANEL)).overflow_y_scroll()
                    .child(div().text_sm().text_color(rgb(TEXT)).child(SharedString::from(format!(
                        "{} · {}/{}", cap["name"].as_str().unwrap_or(""),
                        cap["kind"].as_str().unwrap_or(""), cap["id"].as_str().unwrap_or("")))))
                    .child(div().text_xs().text_color(rgb(MUTED)).child(SharedString::from(format!(
                        "状态 {} · 激活 {} 次 · 路径 {}", cap["status"].as_str().unwrap_or(""),
                        cap["activation_count"].as_i64().unwrap_or(0), cap["path"].as_str().unwrap_or("—")))))
                    .child(
                        div().flex().flex_row().gap_2().child(activate).child(
                            div().id("cap-edit-manifest") .debug_selector(|| "cap-edit-manifest".to_string()).px_2().py_1().rounded_md()
                                .border_1().border_color(rgb(BORDER)).text_xs()
                                .text_color(rgb(ACCENT)).cursor_pointer()
                                .on_click(move |_, window, cx| {
                                    let text = manifest_for_edit.clone();
                                    AppContext::update_entity(cx, &ev, |this, cx| {
                                        this.cap_start_edit(text.clone(), window, cx);
                                    });
                                })
                                .child(SharedString::from("编辑 manifest")),
                        ),
                    )
                    .children(if self.cap_manifest_open {
                        vec![
                            div().w_full()
                                .child(Textarea::new(&self.cap_manifest_state)
                                    .w_full().h(px(180.)))
                                .into_any(),
                            div().id("cap-save-manifest") .debug_selector(|| "cap-save-manifest".to_string()).px_2().py_1().rounded_md()
                                .bg(rgb(ACCENT)).text_xs().text_color(rgb(BG))
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &sv, |this, cx| {
                                        this.cap_save_manifest(cx);
                                    });
                                })
                                .child(SharedString::from("保存（写意图）")).into_any(),
                            div().text_xs().text_color(rgb(MUTED)).child(SharedString::from(
                                "保存会重发 capability/register 并写审计；仅本地能力可改",
                            )).into_any(),
                        ]
                    } else {
                        Vec::new()
                    })
                    .child(
                        div().text_xs().text_color(rgb(TEXT))
                            .child(SharedString::from(manifest)),
                    )
                    .child(
                        div().text_xs().text_color(rgb(TEXT)).child(SharedString::from(
                            d.get("skill").and_then(|s| s["content"].as_str())
                                .map(|c| format!("SKILL.md\n{c}")).unwrap_or_default(),
                        )),
                    )
                    .into_any()
            }
            None => div().text_xs().text_color(rgb(MUTED)).child(SharedString::from(
                "选择能力查看详情；完整文本在激活时才读取",
            )).into_any(),
        };
        detail
    }
}
