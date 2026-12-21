//! 设置面板渲染（权限行、控制项）。

use gpui_kit::component::input::Input;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::{json, Value};

use crate::ui::app::settings_numeric::preset_tiers;
use crate::ui::*;

impl ApiaristView {
    /// 设置：范围校验、即时生效、OPEN 标注（需求 §13）。
    pub(crate) fn render_settings(
        &mut self,
        window: &mut Window,
        view: &Entity<Self>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = view.clone();
        if !self.settings.permissions_loaded {
            self.settings.permissions_loaded = true;
            self.refresh_permissions(cx);
        }
        self.sync_setting_inputs(window, cx);
        let mut rows: Vec<AnyElement> = Vec::new();
        rows.push(self.settings_perm_row(&view));
        rows.push(self.render_roles_section(window, &view, cx));
        rows.extend(self.settings_control_rows(window, &view, cx));
        if rows.is_empty() {
            rows.push(
                div()
                    .text_sm()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from("正在读取设置…"))
                    .into_any(),
            );
        }

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .p_4()
            .gap_3()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_lg()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from("治理设置")),
                    )
                    .child(
                        div()
                            .id("settings-restore-defaults")
                            .debug_selector(|| "settings-restore-defaults".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .on_click({
                                let rv = view.clone();
                                move |_, _, cx| {
                                    AppContext::update_entity(cx, &rv, |this, cx| {
                                        this.restore_settings_defaults(cx);
                                    });
                                }
                            })
                            .child(SharedString::from("恢复默认")),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(
                        "变更即时生效并写审计；容量与保留期为演示口径，不构成产品承诺（FR-SET-03）",
                    )),
            )
            .child(
                div()
                    .id("settings-scroll")
                    .debug_selector(|| "settings-scroll".to_string())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .gap_2()
                    .overflow_y_scroll()
                    .children(rows),
            )
            .into_any()
    }

    #[rustfmt::skip]
    fn settings_perm_row(&self, view: &Entity<Self>) -> AnyElement {
        let mut perm_rows: Vec<AnyElement> = Vec::new();
        if self.settings.permission_grants.is_empty() {
            perm_rows.push(
                div().text_sm().text_color(rgb(MUTED)).child("（暂无授权）").into_any(),
            );
        }
        for g in &self.settings.permission_grants {
            let grant_id = g.get("grantId").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let kind = g.get("kind").and_then(|v| v.as_str()).unwrap_or("—").to_string();
            let scope = g.get("scope").and_then(|v| v.as_str()).unwrap_or("—").to_string();
            let server = g.get("server").and_then(|v| v.as_str()).unwrap_or("—").to_string();
            let tool = g.get("tool").and_then(|v| v.as_str()).unwrap_or("—").to_string();
            let created = g.get("createdAt").and_then(|v| v.as_str()).unwrap_or("—").to_string();
            let rv = view.clone();
            let rid = grant_id.clone();
            perm_rows.push(
                div().id(format!("perm-row-{grant_id}")) .debug_selector(|| format!("perm-row-{grant_id}")).flex().flex_row().items_center()
                    .gap_2().px_2().py_1().border_b_1().border_color(rgb(BORDER))
                    .child(div().text_xs().text_color(rgb(TEXT)).child(format!("{kind} · {scope}")))
                    .child(div().text_xs().text_color(rgb(MUTED)).child(format!("server: {server}")))
                    .child(div().text_xs().text_color(rgb(MUTED)).child(format!("tool: {tool}")))
                    .child(div().text_xs().text_color(rgb(MUTED)).child(format!("created: {created}")))
                    .child(
                        div().id(format!("perm-revoke-{grant_id}")) .debug_selector(|| format!("perm-revoke-{grant_id}")).px_2().py_1()
                            .rounded_md().border_1().border_color(rgb(DANGER))
                            .text_xs().text_color(rgb(DANGER)).cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &rv, |this, cx| {
                                    this.revoke_permission(rid.clone(), cx);
                                });
                            })
                            .child("撤销"),
                    )
                    .into_any(),
            );
        }
        div().id("settings-permissions") .debug_selector(|| "settings-permissions".to_string()).flex().flex_col().gap_1().p_3()
            .rounded_md().border_1().border_color(rgb(BORDER)).bg(rgb(PANEL))
            .child(div().text_sm().text_color(rgb(TEXT)).child("授权"))
            .children(perm_rows)
            .into_any()
    }

    #[rustfmt::skip]
    fn settings_control_rows(&mut self, window: &mut Window, view: &Entity<Self>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows: Vec<AnyElement> = Vec::new();
        // schema 只有内核登记的几项，克隆一份换取 `&mut self`（输入框要懒建）。
        let schema = self.settings.schema.clone();
        for spec in &schema {
            let key = spec["key"].as_str().unwrap_or("").to_string();
            let is_bool = spec["kind"].as_str() == Some("bool");
            let current = self
                .settings
                .values
                .get(&key)
                .cloned()
                .unwrap_or(Value::Null);
            let mut controls: Vec<AnyElement> = Vec::new();
            if is_bool {
                let next = !current.as_bool().unwrap_or(false);
                let bv = view.clone();
                let bk = key.clone();
                controls.push(
                    div().id(format!("setting-toggle-{key}")) .debug_selector(|| format!("setting-toggle-{key}")).px_2().py_1().rounded_md()
                        .border_1().border_color(rgb(BORDER)).text_xs()
                        .text_color(rgb(ACCENT)).cursor_pointer()
                        .on_click(move |_, _, cx| {
                            let bk = bk.clone();
                            AppContext::update_entity(cx, &bv, |this, cx| {
                                this.update_setting(bk.clone(), json!(next), cx);
                            });
                        })
                        .child(SharedString::from(if next { "开启" } else { "关闭" }))
                        .into_any(),
                );
            } else {
                // 数值项（W27f）：−/＋ 两端 + 居中可键入框 + 档位预设，不引滑杆。
                let cur = current.as_i64().unwrap_or(0);
                let min = spec["min"].as_i64().unwrap_or(i64::MIN);
                let max = spec["max"].as_i64().unwrap_or(i64::MAX);
                // selector 用稳定方向键 inc/dec，不用「−/＋」字符（契约表禁非 ASCII 键）。
                let stepper = |dir: &'static str, delta: i64| -> AnyElement {
                    let label: &'static str = if delta < 0 { "−" } else { "+" };
                    let dv = view.clone();
                    let dk = key.clone();
                    let next = (cur + delta).clamp(min, max);
                    div().id(format!("setting-step-{key}-{dir}")) .debug_selector(|| format!("setting-step-{key}-{dir}")).px_2().py_1()
                        .rounded_md().border_1().border_color(rgb(BORDER)).text_xs()
                        .text_color(rgb(if (cur + delta) == next { ACCENT } else { MUTED }))
                        .cursor_pointer()
                        .on_click(move |_, _, cx| {
                            let dk = dk.clone();
                            AppContext::update_entity(cx, &dv, |this, cx| {
                                this.update_setting(dk.clone(), json!(next), cx);
                            });
                        })
                        .child(SharedString::from(label)).into_any()
                };
                let input = self.setting_input(&key, window, cx);
                controls.push(stepper("dec", -1));
                // 输入框要能被用例定位：数值项的「键入 → 回车提交」是主路径之一，
                // 挂不上 selector 就等于这条路径永远测不到。
                controls.push(
                    div().w(px(72.)).debug_selector(|| format!("setting-input-{key}")).child(Input::new(&input)).into_any(),
                );
                controls.push(stepper("inc", 1));
                for tier in preset_tiers(&key, min, max) {
                    let tv = view.clone();
                    let tk = key.clone();
                    controls.push(
                        div().id(format!("setting-tier-{key}-{tier}")) .debug_selector(|| format!("setting-tier-{key}-{tier}")).px_2().py_1()
                            .rounded_md().border_1().border_color(rgb(BORDER)).text_xs()
                            .text_color(rgb(if tier == cur { ACCENT } else { MUTED }))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                let tk = tk.clone();
                                AppContext::update_entity(cx, &tv, |this, cx| {
                                    this.update_setting(tk.clone(), json!(tier), cx);
                                });
                            })
                            .child(SharedString::from(tier.to_string())).into_any(),
                    );
                }
            }
            let rv = view.clone();
            let rk = key.clone();
            let default = serde_json::from_str(spec["default"].as_str().unwrap_or("null"))
                .unwrap_or(Value::Null);
            controls.push(
                div().id(format!("setting-reset-{key}")) .debug_selector(|| format!("setting-reset-{key}")).px_2().py_1().rounded_md()
                    .border_1().border_color(rgb(BORDER)).text_xs()
                    .text_color(rgb(MUTED)).cursor_pointer()
                    .on_click(move |_, _, cx| {
                        let rk = rk.clone();
                        let default = default.clone();
                        AppContext::update_entity(cx, &rv, |this, cx| {
                            this.update_setting(rk.clone(), default.clone(), cx);
                        });
                    })
                    .child(SharedString::from("默认")).into_any(),
            );
            rows.push(
                div().id(format!("setting-{key}")) .debug_selector(|| format!("setting-{key}")).flex().flex_row().items_center()
                    .gap_2().p_3().rounded_md().border_1().border_color(rgb(BORDER))
                    .bg(rgb(PANEL))
                    .child(
                        div().flex().flex_col().flex_1().gap_1()
                            .child(
                                div().flex().flex_row().items_center().gap_2()
                                    .child(div().text_sm().text_color(rgb(TEXT))
                                        .child(SharedString::from(key.clone())))
                                    .child(div().text_xs().text_color(rgb(MUTED)).child(
                                        SharedString::from(spec["note"].as_str().unwrap_or("")),
                                    ))
                                    .children(if spec["open"].as_bool().unwrap_or(false) {
                                        vec![div().px_1().rounded_sm().bg(rgb(WARN))
                                            .text_xs().text_color(rgb(BG))
                                            .child(SharedString::from("OPEN")).into_any()]
                                    } else {
                                        Vec::new()
                                    }),
                            )
                            .child(div().text_xs().text_color(rgb(ACCENT)).child(
                                SharedString::from(format!(
                                    "当前 {} · 默认 {} · 范围 {}–{}",
                                    current, spec["default"].as_str().unwrap_or(""),
                                    spec["min"].as_i64().map(|n| n.to_string())
                                        .unwrap_or_else(|| "—".into()),
                                    spec["max"].as_i64().map(|n| n.to_string())
                                        .unwrap_or_else(|| "—".into()),
                                )),
                            )),
                    )
                    .child(div().flex().flex_row().gap_1().children(controls))
                    .into_any(),
            );
        }
        rows
    }
}
