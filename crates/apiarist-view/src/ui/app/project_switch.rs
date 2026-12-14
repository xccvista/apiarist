//! 项目切换浮层。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::*;

impl ApiaristView {
    /// 「切换项目」弹窗：按行业分组，点卡切换。
    ///
    /// 原型（`apiarist-ui-prototype.html:4265-4278`）的卡片信息：项目名 + 当前 + 目录 +
    /// N 会话·N 资产·N 需求。新建项目**不放在这里**（原型把它放在行业页项目实例）。
    pub(crate) fn render_project_switch(&self, view: &Entity<Self>) -> AnyElement {
        // 组名优先用行业包的名字（「通用底座」），拿不到才退回 id（`general`）。
        let pack_label = |id: &str| -> String {
            self.ind_packs
                .iter()
                .find(|p| p["id"].as_str() == Some(id))
                .and_then(|p| p["name"].as_str())
                .map(str::to_string)
                .unwrap_or_else(|| id.to_string())
        };
        // 分组保序：按 projects 的既有顺序第一次出现的行业名归组。
        let mut groups: Vec<(String, Vec<&ProjectItem>)> = Vec::new();
        for p in &self.projects {
            let g = p
                .industry
                .as_deref()
                .map(&pack_label)
                .unwrap_or_else(|| "未绑定行业包".to_string());
            match groups.iter_mut().find(|(name, _)| name == &g) {
                Some((_, items)) => items.push(p),
                None => groups.push((g, vec![p])),
            }
        }
        let mut group_nodes: Vec<AnyElement> = Vec::new();
        for (gname, items) in groups {
            let count = items.len();
            let mut cards: Vec<AnyElement> = Vec::new();
            for p in items {
                let is_current = p.id == self.active_project;
                let v = view.clone();
                let pid = p.id.clone();
                let badge = if is_current {
                    div()
                        .px_1()
                        .rounded_full()
                        .bg(rgb(ACCENT))
                        .text_xs()
                        .text_color(rgb(PANEL))
                        .child("当前")
                        .into_any()
                } else {
                    div().into_any()
                };
                cards.push(
                    div()
                        .id(format!("switch-proj-{}", p.id))
                        .debug_selector(|| format!("switch-proj-{}", p.id))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .p_2()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(if is_current { ACCENT } else { BORDER }))
                        .cursor_pointer()
                        .hover(|s| s.bg(rgb(BG)))
                        .on_click(move |_, _, cx| {
                            AppContext::update_entity(cx, &v, |this, cx| {
                                this.modal = None;
                                this.select_project(pid.clone(), cx);
                                cx.notify();
                            });
                        })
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
                                        .child(SharedString::from(p.name.clone())),
                                )
                                .child(badge),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(SharedString::from(format!(
                                    "{} 会话 · {} 资产 · {} 需求",
                                    p.session_count, p.asset_count, p.spec_count
                                ))),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(rgb(MUTED))
                                .child(SharedString::from(
                                    p.root_dir
                                        .clone()
                                        .unwrap_or_else(|| "（未设置工作目录）".to_string()),
                                )),
                        )
                        .into_any(),
                );
            }
            group_nodes.push(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(format!("{gname} · {count} 个项目"))),
                    )
                    .children(cards)
                    .into_any(),
            );
        }
        let current_name = self
            .projects
            .iter()
            .find(|p| p.id == self.active_project)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "（未选择）".to_string());
        let close_view = view.clone();
        let workspace_view = view.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_sm().text_color(rgb(TEXT)).child("切换项目"))
            .child(
                div()
                    .id("project-switch-list")
                    .debug_selector(|| "project-switch-list".to_string())
                    .flex()
                    .flex_col()
                    .gap_3()
                    .h(px(320.))
                    .overflow_y_scroll()
                    .children(group_nodes),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(format!("当前项目：{current_name}"))),
                    )
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("project-switch-close")
                            .debug_selector(|| "project-switch-close".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &close_view, |this, cx| {
                                    this.modal = None;
                                    cx.notify();
                                });
                            })
                            .child("关闭"),
                    )
                    .child(
                        div()
                            .id("project-switch-workspace")
                            .debug_selector(|| "project-switch-workspace".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(ACCENT))
                            .text_xs()
                            .text_color(rgb(PANEL))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &workspace_view, |this, cx| {
                                    this.modal = None;
                                    this.set_view(shell::View::Assets, cx);
                                });
                            })
                            .child("打开项目工作区"),
                    ),
            )
            .into_any()
    }
}
