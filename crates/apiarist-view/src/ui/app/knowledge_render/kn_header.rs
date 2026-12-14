//! 知识页页头：「知识投影」标题 + 项目切换 chips + 账本水位 pill。

use crate::ui::*;

impl ApiaristView {
    /// 知识页页头行：标题、项目 chips、账本水位（seq + 需求数）。
    pub(super) fn render_kn_header(&mut self, view: &Entity<Self>) -> AnyElement {
        let project_chips = self.render_kn_project_chips(view);
        let ledger_pill = format!(
            "账本水位 seq {} · {} 个需求",
            self.kn_summary["max_seq"].as_i64().unwrap_or(0),
            self.kn_specs.len()
        );
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_lg()
                    .text_color(rgb(TEXT))
                    .child(SharedString::from("知识投影")),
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
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(MUTED))
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(ledger_pill)),
            )
            .into_any()
    }
}
