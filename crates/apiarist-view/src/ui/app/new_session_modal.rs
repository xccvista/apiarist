//! 「新建会话」弹窗（#78）：项目（按当前行业过滤）/ 行业包继承 / 装配预览 / 工作目录 / 模型服务。

use gpui_kit::component::input::Input;
use gpui_kit::InteractiveElement;

use crate::ui::app::dir_dialog::DirPick;
use crate::ui::*;

impl ApiaristView {
    /// 「新建会话」弹窗（原型 `apiarist-ui-prototype.html:5108-5116`）。
    ///
    /// 项目只列当前行业下的实例（会话继承项目边界）；模型按内核能力选**端点**，
    /// 内核取该端点首个模型（`session/new` 的 `providerRef`），不是任意模型。
    pub(crate) fn render_new_session(&self, view: &Entity<Self>) -> AnyElement {
        let chosen_id = self
            .overlay
            .ns_project
            .clone()
            .unwrap_or_else(|| self.active_project.clone());
        let chosen = self.projects.iter().find(|p| p.id == chosen_id);
        let project_name = chosen
            .map(|p| p.name.clone())
            .unwrap_or_else(|| "（未选择项目）".to_string());
        let industry = chosen
            .and_then(|p| p.industry.clone())
            .unwrap_or_else(|| "未绑定行业包".to_string());
        // 原型口径：只列当前行业下的项目；当前项目本身与已选项目始终保留，避免选空。
        let active_industry = self
            .projects
            .iter()
            .find(|p| p.id == self.active_project)
            .and_then(|p| p.industry.clone());
        let options: Vec<(String, String)> = self
            .projects
            .iter()
            .filter(|p| {
                active_industry.is_none() || p.industry == active_industry || p.id == chosen_id
            })
            .map(|p| (p.id.clone(), p.name.clone()))
            .collect();

        let mut project_chips: Vec<AnyElement> = Vec::new();
        for (id, name) in options {
            project_chips.push(ns_chip(
                view,
                "ns-project",
                &id,
                &name,
                id == chosen_id,
                |this, id| {
                    this.overlay.ns_project = Some(id);
                },
            ));
        }
        if project_chips.is_empty() {
            project_chips.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from("（当前行业下没有可选项目）"))
                    .into_any(),
            );
        }

        let selected_ep = self
            .overlay
            .ns_endpoint
            .clone()
            .or_else(|| self.active_endpoint_id().map(str::to_string));
        let mut endpoint_chips: Vec<AnyElement> = Vec::new();
        for ep in &self.endpoints {
            let label = match ep.models.first() {
                Some(m) => format!("{} · {m}", ep.name),
                None => ep.name.clone(),
            };
            let selected = selected_ep.as_deref() == Some(ep.id.as_str());
            endpoint_chips.push(ns_chip(
                view,
                "ns-endpoint",
                &ep.id,
                &label,
                selected,
                |this, id| {
                    this.overlay.ns_endpoint = Some(id);
                },
            ));
        }
        if endpoint_chips.is_empty() {
            endpoint_chips.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from("（模型服务尚未加载）"))
                    .into_any(),
            );
        }

        let submit_view = view.clone();
        let close_view = view.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_sm().text_color(rgb(TEXT)).child("新建会话"))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(format!(
                        "项目：{project_name} · 行业包：{industry}（继承）"
                    ))),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from("项目（只列当前行业）")),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_1()
                    .children(project_chips),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(
                        "装配预览：上下文 = 内核基座 + 行业包语义 + 项目约束 + 会话目标；工具 = 内核工具 + 行业动作 + 项目数据源；声明不等于授权。",
                    )),
            )
            .child(Input::new(&self.ns_name).w_full())
            .child(self.dir_input_row(view, DirPick::NewSession))
            .child(div().text_xs().text_color(rgb(MUTED)).child(
                "目录留空由内核自动分配；填绝对路径则绑定已有目录（不得与其它会话目录互相包含）。",
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from("模型服务（新建时取该端点首个模型）")),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_1()
                    .children(endpoint_chips),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("new-session-cancel")
                                                     .debug_selector(|| "new-session-cancel".to_string())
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
                            .child("取消"),
                    )
                    .child(
                        div()
                            .id("new-session-submit")
                                                     .debug_selector(|| "new-session-submit".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(ACCENT))
                            .text_xs()
                            .text_color(rgb(PANEL))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &submit_view, |this, cx| {
                                    this.submit_new_session(cx);
                                });
                            })
                            .child("创建会话"),
                    ),
            )
            .into_any()
    }
}

/// 弹窗里的可点选胶囊：选中态用主色填充，未选中用描边。
fn ns_chip<F>(
    view: &Entity<ApiaristView>,
    prefix: &str,
    id: &str,
    label: &str,
    selected: bool,
    apply: F,
) -> AnyElement
where
    F: Fn(&mut ApiaristView, String) + 'static,
{
    let v = view.clone();
    let click_id = id.to_string();
    div()
        .id(format!("{prefix}-{id}"))
        .debug_selector(|| format!("{prefix}-{id}"))
        .px_2()
        .py_1()
        .rounded_md()
        .border_1()
        .border_color(rgb(if selected { ACCENT } else { BORDER }))
        .bg(rgb(if selected { ACCENT } else { PANEL }))
        .text_xs()
        .text_color(rgb(if selected { PANEL } else { MUTED }))
        .cursor_pointer()
        .on_click(move |_, _, cx| {
            let id = click_id.clone();
            AppContext::update_entity(cx, &v, |this, cx| {
                apply(this, id);
                cx.notify();
            });
        })
        .child(SharedString::from(label.to_string()))
        .into_any()
}
