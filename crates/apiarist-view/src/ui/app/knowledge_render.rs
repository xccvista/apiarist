//! 知识面板渲染：本文件是模块根，负责组合 `kn_*` 各区块。

use crate::ui::*;

mod kn_cards;
mod kn_columns;
mod kn_header;
mod kn_legend;
mod kn_overview;
mod kn_pending;
mod kn_provenance;
mod kn_reader;
mod kn_snapshot;
mod kn_source;
mod kn_spec;
mod kn_statusbar;
mod kn_time;

impl ApiaristView {
    /// 知识页：项目概览 + 需求切换 + 源文档 / 快照时间线 / 知识卡与 Provenance（需求 §9）。
    pub(crate) fn render_knowledge(
        &mut self,
        view: &Entity<Self>,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = view.clone();
        let tab_bar = self.render_kn_tab_bar(&view);
        if self.kn_tab == "spec" {
            return self.render_kn_spec(&view, tab_bar);
        }
        let header = self.render_kn_header(&view);
        let summary_cards = self.render_kn_summary();
        let spec_chips = self.render_kn_spec_chips(&view);
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .p_4()
            .gap_3()
            // 概览页也要挂页签栏：此前只在 spec 分支挂了 tab_bar，
            // 概览页看不到「概览 / Spec」入口，切不过去也切不回来。
            .child(tab_bar)
            .child(header)
            .child(self.project_scope_bar(&view, shell::View::Knowledge))
            .child(self.render_reader(&view))
            .child(self.render_kn_status_bar())
            .child(self.render_kn_legend())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .children(summary_cards),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .children(spec_chips),
            )
            .child(self.render_kn_columns(&view))
            .into_any()
    }
}
