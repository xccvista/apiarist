//! 待复核历史面板：查询按钮、状态行与逐条撤回。

use gpui_kit::component::button::Button;
use gpui_kit::InteractiveElement;

use crate::ui::app::project_preview::PendingPhase;
use crate::ui::*;

impl ApiaristView {
    /// 待复核历史：显式查询 + 逐条撤回。撤回只移出列表，记录保留作审计。
    pub(super) fn render_pending_history(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let load_view = view.clone();
        let mut nodes: Vec<AnyElement> = vec![div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(ACCENT))
                    .child("待复核历史（不会作为执行依据）"),
            )
            .child(
                Button::new("ind-preview-pending-load")
                    .debug_selector(|| "ind-preview-pending-load".to_string())
                    .label(
                        if matches!(self.preview.pending.phase, PendingPhase::Loading) {
                            "正在查询…"
                        } else {
                            "查询待复核"
                        },
                    )
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &load_view, |this, cx| {
                            this.load_pending_history(cx);
                        });
                    }),
            )
            .into_any()];
        if let Some((text, tone)) = self.pending_status() {
            nodes.push(
                div()
                    .id("ind-preview-pending-status")
                    .debug_selector(|| "ind-preview-pending-status".to_string())
                    .text_xs()
                    .text_color(rgb(tone))
                    .child(SharedString::from(text))
                    .into_any(),
            );
        }
        for (index, entry) in self.preview.pending.entries().iter().enumerate() {
            let retract_view = view.clone();
            let id = entry.id.clone();
            let short: String = entry.commit.chars().take(10).collect();
            nodes.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .id(format!("ind-preview-pending-{}", index + 1))
                            .debug_selector(|| format!("ind-preview-pending-{}", index + 1))
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from(format!("{short}  {}", entry.subject))),
                    )
                    .child(
                        Button::new(format!("ind-preview-pending-retract-{}", index + 1))
                            .debug_selector(|| format!("ind-preview-pending-retract-{}", index + 1))
                            .label("撤回")
                            .on_click(move |_, _, cx| {
                                let id = id.clone();
                                AppContext::update_entity(cx, &retract_view, |this, cx| {
                                    this.retract_pending_entry(id, cx);
                                });
                            }),
                    )
                    .into_any(),
            );
        }
        nodes
    }

    /// 待复核列表的状态行：提示优先，否则按阶段给文案。
    fn pending_status(&self) -> Option<(String, u32)> {
        if !self.preview.pending.hint.is_empty() {
            let tone = if self.preview.pending.hint_ok {
                OK
            } else {
                WARN
            };
            return Some((self.preview.pending.hint.clone(), tone));
        }
        match &self.preview.pending.phase {
            PendingPhase::Idle => None,
            PendingPhase::Loading => Some(("正在查询待复核历史…".to_string(), MUTED)),
            PendingPhase::Ready(entries) if entries.is_empty() => {
                Some(("暂无待复核历史".to_string(), MUTED))
            }
            PendingPhase::Ready(entries) => Some((
                format!(
                    "共 {} 条待复核；撤回后不再列入，但记录保留作审计。",
                    entries.len()
                ),
                MUTED,
            )),
            PendingPhase::Retracting { .. } => Some(("正在撤回…".to_string(), MUTED)),
            PendingPhase::Failed { message } => Some((message.clone(), WARN)),
        }
    }
}
