//! 设置页「Agent 角色配置」区块渲染。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::Value;

use crate::ui::test_selectors as sel;
use crate::ui::*;

fn source_label(source: &str) -> &'static str {
    match source {
        "builtin" => "内置",
        "copied" => "复制",
        _ => "自定义",
    }
}

fn preview_text(prompt: &str) -> String {
    let mut out: String = prompt.chars().take(240).collect();
    if prompt.chars().count() > 240 {
        out.push('…');
    }
    out
}

impl ApiaristView {
    fn sync_role_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings.roles.inputs_stale {
            return;
        }
        if let Some(ed) = self.settings.roles.editor.clone() {
            let (name, model, prompt) = ed.baseline;
            let name_state = self.settings.roles.name_input.clone();
            cx.update_entity(&name_state, |st, st_cx| {
                st.set_value(name, window, st_cx);
            });
            let model_state = self.settings.roles.model_input.clone();
            cx.update_entity(&model_state, |st, st_cx| {
                st.set_value(model, window, st_cx);
            });
            let prompt_state = self.settings.roles.prompt_input.clone();
            cx.update_entity(&prompt_state, |st, st_cx| {
                st.set_value(prompt, window, st_cx);
            });
        }
        self.settings.roles.inputs_stale = false;
    }

    /// 设置页内「Agent 角色配置」区块（V2-14 / FR-MODEL-06）。
    pub(crate) fn render_roles_section(
        &mut self,
        window: &mut Window,
        view: &Entity<Self>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.sync_role_inputs(window, cx);
        let roles = self.settings.roles.roles.clone();
        let editor = self.settings.roles.editor.clone();
        let preview_open = self.settings.roles.preview_open.clone();
        let confirm = self.settings.roles.confirm_discard;
        let loaded = self.settings.roles.loaded;
        let project_name = self
            .projects
            .iter()
            .find(|p| p.id == self.active_project)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| self.active_project.clone());
        let name_input = self.settings.roles.name_input.clone();
        let model_input = self.settings.roles.model_input.clone();
        let prompt_input = self.settings.roles.prompt_input.clone();

        let mut rows: Vec<AnyElement> = Vec::new();
        if roles.is_empty() {
            let text = if loaded {
                "（暂无角色，点击「新建角色」创建）"
            } else {
                "正在读取角色…"
            };
            rows.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(text))
                    .into_any(),
            );
        }
        for role in &roles {
            let id = role
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let name = role
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let model = role
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let source = role
                .get("source")
                .and_then(Value::as_str)
                .unwrap_or("custom");
            let enabled = role
                .get("enabled")
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let revision = role.get("revision").and_then(Value::as_i64).unwrap_or(0);
            let prompt = role
                .get("prompt")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            let model_text = if model.is_empty() {
                "默认模型".to_string()
            } else {
                model
            };
            let previewing = preview_open.as_deref() == Some(id.as_str());

            let mut actions: Vec<AnyElement> = Vec::new();
            actions.push(self.role_button(
                view,
                format!("role-preview-{id}"),
                if previewing { "收起" } else { "预览" },
                ACCENT,
                {
                    let rid = id.clone();
                    move |this, cx| this.role_toggle_preview(rid.clone(), cx)
                },
            ));
            actions.push(
                self.role_button(view, format!("role-edit-{id}"), "编辑", ACCENT, {
                    let rid = id.clone();
                    move |this, cx| this.role_open_edit(rid.clone(), cx)
                }),
            );
            actions.push(
                self.role_button(view, format!("role-copy-{id}"), "复制", ACCENT, {
                    let rid = id.clone();
                    move |this, cx| this.role_open_copy(rid.clone(), cx)
                }),
            );
            let (toggle_id, toggle_label, enable, toggle_color) = if enabled {
                (format!("role-disable-{id}"), "停用", false, WARN)
            } else {
                (format!("role-enable-{id}"), "启用", true, ACCENT)
            };
            actions.push(
                self.role_button(view, toggle_id, toggle_label, toggle_color, {
                    let rid = id.clone();
                    move |this, cx| this.role_toggle_enabled(rid.clone(), enable, cx)
                }),
            );

            let mut row = div()
                .id(format!("role-row-{id}"))
                .debug_selector(|| format!("role-row-{id}"))
                .flex()
                .flex_col()
                .gap_1()
                .p_2()
                .rounded_md()
                .border_1()
                .border_color(rgb(BORDER))
                .bg(rgb(BG))
                .child(
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_sm()
                                .text_color(rgb(TEXT))
                                .child(SharedString::from(name)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(SharedString::from(source_label(source))),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(TEXT))
                                .child(SharedString::from(model_text)),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(if enabled { OK } else { MUTED }))
                                .child(SharedString::from(if enabled {
                                    "启用"
                                } else {
                                    "停用"
                                })),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(SharedString::from(format!("v{revision}"))),
                        )
                        .child(div().flex().flex_row().gap_1().children(actions)),
                );
            if previewing {
                row = row.child(
                    div()
                        .id(format!("role-prompt-preview-{id}"))
                        .debug_selector(|| format!("role-prompt-preview-{id}"))
                        .text_xs()
                        .text_color(rgb(TEXT))
                        .child(SharedString::from(preview_text(&prompt))),
                );
            }
            rows.push(row.into_any());
        }

        if let Some(ed) = &editor {
            rows.push(self.render_role_editor(
                view,
                ed,
                confirm,
                &name_input,
                &model_input,
                &prompt_input,
            ));
        }

        let create_view = view.clone();
        div()
            .id(sel::SETTINGS_ROLES)
            .debug_selector(|| sel::SETTINGS_ROLES.to_string())
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(rgb(TEXT))
                                    .child(SharedString::from("Agent 角色配置")),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child(SharedString::from(format!("项目：{project_name}"))),
                            ),
                    )
                    .child(
                        div()
                            .id(sel::ROLE_CREATE)
                            .debug_selector(|| sel::ROLE_CREATE.to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(ACCENT))
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &create_view, |this, cx| {
                                    this.role_open_create(cx);
                                });
                            })
                            .child(SharedString::from("新建角色")),
                    ),
            )
            .children(rows)
            .into_any()
    }
}
