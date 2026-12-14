//! 行业面板渲染：本文件是模块根，负责组合 `ind_*` 各区块。

use crate::ui::*;

mod ind_base;
mod ind_chain;
mod ind_chain_segments;
mod ind_header;
mod ind_instance;
mod ind_pack_actions;
mod ind_pack_detail;
mod ind_pack_list;
mod ind_project_card;
mod ind_toolgen;

impl ApiaristView {
    /// 行业页：基座契约 / 行业包 / 项目实例 / 需求链路（需求 §8）。
    pub(crate) fn render_industry(
        &mut self,
        view: &Entity<Self>,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = view.clone();
        let active_pack = self
            .projects
            .iter()
            .find(|p| p.id == self.active_project)
            .and_then(|p| p.industry.clone());
        let breadcrumb = self.render_ind_breadcrumb();
        let tab_nodes = self.render_ind_tabs(&view);
        let auto_follow_toggle = self.render_ind_auto_follow(&view);
        let header = self.render_ind_header(&view);
        let content: AnyElement = match self.ind_tab.as_str() {
            "toolgen" => self.render_ind_toolgen(&view),
            "base" => self.render_ind_base(),
            "instance" => self.render_ind_instance(&view),
            "chain" => self.render_ind_chain(&view),
            _ => self.render_ind_packs(&view, active_pack.as_deref()),
        };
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
                    .gap_3()
                    .child(
                        div()
                            .text_lg()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from("行业")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(breadcrumb)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_1()
                    .children(tab_nodes),
            )
            .children(if self.ind_tab == "packs" {
                vec![div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(auto_follow_toggle)
                    .into_any()]
            } else {
                Vec::new()
            })
            .child(header)
            .child(content)
            .into_any()
    }
}
