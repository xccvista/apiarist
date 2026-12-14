//! 检查器「装配」页：四层上下文、会话概览与上下文/工具摘要。
//!
//! 原型在此页显示 token 分层条与行业包修订，原实现的「概览/上下文/工具」
//! 三页信息保留为页内区块，不丢能力（其中「证据」页改由消息流承担）。

use crate::ui::*;
use crate::*;

/// 把各层 token 折算成 8–100 的条宽，避免 0 token 的层完全看不见。
pub(crate) fn bar_width(value: usize, max: usize) -> f32 {
    if max == 0 {
        return 8.0;
    }
    let ratio = value as f32 / max as f32;
    (ratio * 100.0).clamp(8.0, 100.0)
}

impl ApiaristView {
    pub(crate) fn render_assembly_page(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        let layers = self.context_layer_rows();
        let values: Vec<usize> = layers
            .iter()
            .map(|(_, text)| {
                text.rsplit("≈ ")
                    .next()
                    .and_then(|s| s.split_whitespace().next())
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(0)
            })
            .collect();
        let max = values.iter().copied().max().unwrap_or(0);
        for ((label, text), value) in layers.iter().zip(values.iter().copied()) {
            out.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from(label.to_string()))
                            .child(SharedString::from(format!("{value} tok"))),
                    )
                    .child(
                        div()
                            .h(px(5.))
                            .w_full()
                            .rounded_full()
                            .bg(rgb(BORDER))
                            .child(
                                div()
                                    .h_full()
                                    .w(px(bar_width(value, max) * 2.2))
                                    .rounded_full()
                                    .bg(rgb(ACCENT)),
                            ),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(text.clone())),
                    )
                    .into_any(),
            );
        }
        // 原型在此页还有「行业包语义 / 项目约束」两层，内核尚未把它们拼进 system。
        // 与其摆两条恒 0 的假条，不如把这件事直说（详见 `context_layer_rows` 的注释）。
        out.push(
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child("行业包语义 / 项目约束尚未注入上下文，未计入上方估算")
                .into_any(),
        );
        out.push(section_title("会话概览"));
        if let Some(sid) = self.selected.as_deref() {
            let current = self.sessions.iter().find(|s| s.id == sid);
            let model = current
                .map(|s| s.model.clone())
                .unwrap_or_else(|| self.current_model.clone());
            let count = current
                .map(|s| s.message_count)
                .unwrap_or(self.messages.len() as i64);
            let status = if self.selected_running() {
                "生成中".to_string()
            } else {
                current
                    .map(|s| s.status.clone())
                    .unwrap_or_else(|| "—".to_string())
            };
            out.push(field_row("会话 id", shell::short_id(sid)));
            out.push(field_row(
                "模型",
                if model.is_empty() {
                    "—".into()
                } else {
                    model
                },
            ));
            out.push(field_row("工作目录", tail(&self.working_dir, 34)));
            // #136：改绑目录的界面入口在检查器重写时丢失，只剩命令面板一条路。
            // 这里补回来，复用既有 `open_rebind_dir_modal`（作用于当前选中会话），不新增 RPC。
            let rebind_view = view.clone();
            out.push(
                div()
                    .id("insp-dir-rebind")
                    .debug_selector(|| "insp-dir-rebind".to_string())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(ACCENT))
                    .on_click(move |_, window, cx| {
                        AppContext::update_entity(cx, &rebind_view, |this, cx| {
                            this.open_rebind_dir_modal(window, cx);
                        });
                    })
                    .child("改绑目录…")
                    .into_any(),
            );
            out.push(field_row("消息数", count.to_string()));
            out.push(field_row("状态", status));
            // #70 / #129：装配页显示会话**固定住的**行业包修订号，只有项目已经推进到更高
            // 修订时才给升级入口（原型 2995–2998：`pinned` / `behind`，按钮 `升级到 rev N`）。
            // 判据与会话页头共用 `pack_rev_badge`，两处不会出现「一边说已是最新、一边让升级」。
            let pinned = current.and_then(|s| s.industry_rev);
            let project_rev = self
                .projects
                .iter()
                .find(|p| p.id == self.active_project)
                .and_then(|p| p.industry_rev);
            if let Some((badge, behind)) = pack_rev_badge(pinned, project_rev) {
                out.push(field_row("行业修订", badge));
                if behind {
                    let label = project_rev
                        .map(|r| format!("升级到 rev {r}"))
                        .unwrap_or_else(|| "升级行业修订".to_string());
                    let up_view = view.clone();
                    let up_id = sid.to_string();
                    out.push(
                        div()
                            .id("insp-assembly-upgrade")
                            .debug_selector(|| "insp-assembly-upgrade".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .cursor_pointer()
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .on_click(move |_, _, cx| {
                                let id = up_id.clone();
                                AppContext::update_entity(cx, &up_view, |this, cx| {
                                    this.upgrade_session_industry(id, cx);
                                });
                            })
                            .child(SharedString::from(label))
                            .into_any(),
                    );
                }
            }
        } else {
            out.push(field_row("会话", "未选择".to_string()));
        }
        out.push(section_title("上下文与工具"));
        out.push(field_row(
            "端点",
            if self.current_endpoint.is_empty() {
                "—".into()
            } else {
                self.current_endpoint.clone()
            },
        ));
        out.push(field_row(
            "契约档位",
            if self.profile_label.is_empty() {
                "—".into()
            } else {
                self.profile_label.clone()
            },
        ));
        out.push(field_row(
            "思考强度",
            self.effort_effective.clone().unwrap_or_else(|| "—".into()),
        ));
        out.push(field_row(
            "工具消息",
            format!(
                "{} / {}",
                self.messages.iter().filter(|m| m.role == "tool").count(),
                self.messages.len()
            ),
        ));
        out
    }
}

fn section_title(text: &str) -> AnyElement {
    div()
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(ACCENT))
        .child(SharedString::from(text.to_string()))
        .into_any()
}

#[cfg(test)]
mod tests {
    use super::bar_width;

    #[test]
    fn bar_width_stays_visible_and_bounded() {
        assert_eq!(bar_width(0, 0), 8.0);
        assert_eq!(bar_width(0, 100), 8.0);
        assert_eq!(bar_width(100, 100), 100.0);
        assert_eq!(bar_width(120, 100), 100.0);
    }
}
