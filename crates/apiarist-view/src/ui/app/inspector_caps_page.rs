//! 检查器「能力」页：本会话的 Spec / 插件 / Skill / MCP 挂载与撤销。

use gpui_kit::StatefulInteractiveElement;
use serde_json::json;
use serde_json::Value;

use super::inspector_data::cap_mount_count;
use crate::ui::*;

impl ApiaristView {
    pub(crate) fn inspector_revoke_mcp(
        &mut self,
        server: String,
        tool: String,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "permission/revoke",
                    json!({ "server": server, "tool": tool, "reason": "会话检查器撤销 MCP 授权" }),
                )
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(_) => this.status = "已撤销该 MCP 工具授权".to_string(),
                    Err(e) => this.status = format!("撤销 MCP 授权失败：{e}"),
                }
                this.reload_inspector_tab("grants", cx);
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn render_caps_page(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let enabled: Vec<&Value> = self
            .inspector
            .caps
            .iter()
            .filter(|c| c.get("enabled").and_then(|v| v.as_bool()).unwrap_or(false))
            .collect();
        let plugins: Vec<&Value> = enabled
            .iter()
            .copied()
            .filter(|c| c.get("kind").and_then(|v| v.as_str()) == Some("plugin"))
            .collect();
        let skills: Vec<&Value> = enabled
            .iter()
            .copied()
            .filter(|c| c.get("kind").and_then(|v| v.as_str()) == Some("skill"))
            .collect();
        let bound = !self.overlay.spec_bound.is_empty();
        let mut out = vec![
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(SharedString::from(format!(
                    "已挂载 {} 项能力（插件 / Skill / Spec / MCP）",
                    cap_mount_count(&self.inspector.caps, bound, &self.inspector.mcp)
                )))
                .into_any(),
            section("实施上下文 SPEC"),
        ];
        if bound {
            // 名称按**当前绑定的 specId** 查，而不是取列表第一条——改绑到非首个 Spec 时，
            // 取第一条会把名字显示错（`overlay.spec_bound` 由 `load_session_progress` 维护）。
            let name = self
                .kn_spec_list
                .iter()
                .find(|s| {
                    s.get("id").and_then(|v| v.as_str()) == Some(self.overlay.spec_bound.as_str())
                })
                .or_else(|| self.kn_spec_list.first())
                .and_then(|s| s.get("name").and_then(|v| v.as_str()))
                .unwrap_or("已绑定 Spec");
            out.push(self.cap_row(name, "任务完成自动回写进度"));
            let rebind_view = view.clone();
            out.push(
                div()
                    .id("insp-spec-rebind")
                    .debug_selector(|| "insp-spec-rebind".to_string())
                    .text_xs()
                    .text_color(rgb(ACCENT))
                    .cursor_pointer()
                    .child("改绑其它 Spec…")
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &rebind_view, |this, cx| {
                            this.open_spec_picker_modal(cx);
                        });
                    })
                    .into_any(),
            );
        } else {
            let bind_view = view.clone();
            out.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(div().text_xs().text_color(rgb(MUTED)).child("未绑定 Spec"))
                    .child(
                        div()
                            .id("insp-spec-bind")
                            .debug_selector(|| "insp-spec-bind".to_string())
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                // 就地开 Spec 选择器（#76）：不再整页跳知识页。
                                // 内核无解绑，这里只做绑定/改绑。
                                AppContext::update_entity(cx, &bind_view, |this, cx| {
                                    this.open_spec_picker_modal(cx);
                                });
                            })
                            .child("选择要绑定的 Spec…"),
                    )
                    .into_any(),
            );
        }
        out.push(section("插件扩展点"));
        if plugins.is_empty() {
            out.push(empty("无启用插件 · 在能力中心启用后挂载扩展点。"));
        }
        for p in plugins {
            out.push(self.cap_row(
                p.get("name").and_then(|v| v.as_str()).unwrap_or("—"),
                p.get("id").and_then(|v| v.as_str()).unwrap_or(""),
            ));
        }
        out.push(section("SKILLS 索引"));
        if skills.is_empty() {
            out.push(empty("无启用 Skill · 输入 / 查看可用技能。"));
        }
        for k in skills {
            out.push(self.cap_row(
                k.get("name").and_then(|v| v.as_str()).unwrap_or("—"),
                k.get("id").and_then(|v| v.as_str()).unwrap_or(""),
            ));
        }
        out.push(section("MCP 授权记忆 · 单工具"));
        for s in &self.inspector.mcp {
            let server = s
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            for t in s
                .get("tools")
                .and_then(|v| v.as_array())
                .into_iter()
                .flatten()
            {
                if !t.get("granted").and_then(|v| v.as_bool()).unwrap_or(false) {
                    continue;
                }
                let tool = t
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let revoke_view = view.clone();
                let rv_server = server.clone();
                let rv_tool = tool.clone();
                out.push(
                    div()
                        .id(format!("insp-mcp-{server}-{tool}"))
                        .debug_selector(|| format!("insp-mcp-{server}-{tool}"))
                        .flex()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .child(SharedString::from(format!("{server}__{tool}"))),
                        )
                        .child(
                            div()
                                .id(format!("insp-mcp-revoke-{server}-{tool}"))
                                .debug_selector(|| format!("insp-mcp-revoke-{server}-{tool}"))
                                .text_xs()
                                .text_color(rgb(DANGER))
                                .cursor_pointer()
                                .on_click(move |_, _, cx| {
                                    AppContext::update_entity(cx, &revoke_view, |this, cx| {
                                        this.inspector_revoke_mcp(
                                            rv_server.clone(),
                                            rv_tool.clone(),
                                            cx,
                                        );
                                    });
                                })
                                .child("撤销"),
                        )
                        .into_any(),
                );
            }
        }
        out.push(
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child("能力装配只改变本会话可见入口与上下文；文件、脚本与 MCP 授权仍走内核边界。")
                .into_any(),
        );
        out
    }

    fn cap_row(&self, name: &str, detail: &str) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(PANEL))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(TEXT))
                    .child(SharedString::from(name.to_string())),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(detail.to_string())),
            )
            .into_any()
    }
}

fn section(text: &str) -> AnyElement {
    div()
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(ACCENT))
        .child(SharedString::from(text.to_string()))
        .into_any()
}

fn empty(text: &str) -> AnyElement {
    div()
        .text_xs()
        .text_color(rgb(MUTED))
        .child(SharedString::from(text.to_string()))
        .into_any()
}
