//! 知识页三态状态条：还有几处源文档改动没派生、当前定稿停在哪一版。

use crate::ui::*;

impl ApiaristView {
    /// 三态状态条（挂在作用域条之后、图例之前）：
    ///
    /// - dirty > 0 且已有定稿：「N 处未派生改动 · 当前定稿仍是 seq X」
    /// - dirty > 0 且还没有定稿：「N 处未派生改动 · 还没有生效快照，点「锁定派生」生成第一版」
    /// - dirty == 0 且已有定稿：「源文档与快照一致 · 当前定稿 seq X」
    /// - dirty == 0 且没有定稿：「还没有生效快照，点「锁定派生」生成第一版」
    ///
    /// 定稿 seq 是需求级的：取当前选中需求的 `locked_seq`；取不到就按「没有定稿」处理，
    /// 不退化成项目级 `max_seq`（两个不同的数，混用会误导用户）。
    pub(super) fn render_kn_status_bar(&self) -> AnyElement {
        let dirty = self.kn_summary["dirty_count"].as_i64().unwrap_or(0);
        let locked_seq = self
            .kn_specs
            .iter()
            .find(|s| s["id"].as_str() == Some(self.kn_selected_spec.as_str()))
            .and_then(|s| s["locked_seq"].as_i64());
        let (text, color) = match (dirty > 0, locked_seq) {
            (true, Some(seq)) => (
                format!("{} 处未派生改动 · 当前定稿仍是 seq {}", dirty, seq),
                WARN,
            ),
            (true, None) => (
                format!(
                    "{} 处未派生改动 · 还没有生效快照，点「锁定派生」生成第一版",
                    dirty
                ),
                WARN,
            ),
            (false, Some(seq)) => (format!("源文档与快照一致 · 当前定稿 seq {}", seq), OK),
            (false, None) => (
                "还没有生效快照，点「锁定派生」生成第一版".to_string(),
                MUTED,
            ),
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_2()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(rgb(color))
            .text_xs()
            .text_color(rgb(color))
            .child(SharedString::from(text))
            .into_any()
    }
}
