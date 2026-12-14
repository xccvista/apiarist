//! 检查器面板渲染：原型五个可操作页签（装配 / 资产 / 改动 / 授权 / 能力）。
//!
//! 原「概览 / 上下文 / 工具 / 证据 / 装配」五个只读字段页已重排：前三页信息
//! 并入装配页，证据页交给消息流的 verify 卡，资产/改动/授权/能力各自可操作。

use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use super::inspector_data::{cap_mount_count, INSPECTOR_TABS};
use crate::ui::*;

impl ApiaristView {
    pub(crate) fn render_inspector(&self, view: &Entity<Self>) -> AnyElement {
        let v = view.clone();
        let mut tab_bar = div().flex().flex_row().gap_1().flex_wrap();
        for (key, label) in INSPECTOR_TABS {
            let key = key.to_string();
            let v = v.clone();
            let active = self.inspector_tab == key;
            let badge = self.inspector_badge(&key);
            let mut tab = div()
                .id(format!("inspector-tab-{key}"))
                .debug_selector(|| format!("inspector-tab-{key}"))
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .px_2()
                .py_1()
                .rounded_md()
                .cursor_pointer()
                .text_xs()
                .text_color(rgb(if active { ACCENT } else { MUTED }))
                .bg(rgb(if active { USER_BUBBLE } else { BG }))
                .border_1()
                .border_color(rgb(if active { ACCENT } else { BORDER }))
                .on_click(move |_, _, cx| {
                    AppContext::update_entity(cx, &v, |this, cx| {
                        this.set_inspector_tab(&key, cx);
                    });
                })
                .child(SharedString::from(label.to_string()));
            if badge > 0 {
                tab = tab.child(
                    div()
                        .px_1()
                        .rounded_full()
                        .bg(rgb(WARN))
                        .text_color(rgb(0xffffff))
                        .child(SharedString::from(badge.to_string())),
                );
            }
            tab_bar = tab_bar.child(tab);
        }

        let mut fields: Vec<AnyElement> = Vec::new();
        match self.inspector_tab.as_str() {
            "assets" => fields.extend(self.render_assets_page(view)),
            "changes" => fields.extend(self.render_changes_page(view)),
            "grants" => fields.extend(self.render_grants_page(view)),
            "caps" => fields.extend(self.render_caps_page(view)),
            _ => fields.extend(self.render_assembly_page(view)),
        }

        let mut panel = div()
            .flex()
            .flex_col()
            .gap_3()
            .w(px(shell::INSPECTOR_W))
            .flex_shrink_0()
            .min_h(px(0.))
            .p_3()
            .border_l_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(FontWeight::BOLD)
                            .text_color(rgb(TEXT))
                            .child("会话治理"),
                    )
                    // 收起入口画在面板内：面板自己就带着收起按钮，展开入口则由右侧窄条常驻
                    .child(
                        Button::new("apiarist-insp-collapse")
                            .debug_selector(|| "apiarist-insp-collapse".to_string())
                            .label("»")
                            .ghost()
                            .tooltip("隐藏检查器")
                            .on_click({
                                let insp_view = view.clone();
                                move |_, _, cx| {
                                    AppContext::update_entity(cx, &insp_view, |this, cx| {
                                        this.toggle_inspector_panel(cx);
                                    });
                                }
                            }),
                    ),
            )
            .child(tab_bar)
            .child(div().flex().flex_col().gap_2().children(fields));
        if let Some(extra) = self.render_contributed_views("inspector") {
            panel = panel.child(extra);
        }
        panel.into_any()
    }

    fn inspector_badge(&self, key: &str) -> usize {
        match key {
            "assets" => self.inspector.assets.len(),
            "changes" => self
                .change_dirs
                .iter()
                .filter(|d| d.get("state").and_then(|v| v.as_str()) == Some("pending"))
                .count(),
            "grants" => self.inspector.grants.len(),
            "caps" => cap_mount_count(
                &self.inspector.caps,
                !self.overlay.spec_bound.is_empty(),
                &self.inspector.mcp,
            ),
            _ => 0,
        }
    }
}
