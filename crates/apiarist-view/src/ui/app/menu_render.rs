//! 下拉菜单渲染：斜杠命令菜单。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::test_selectors as sel;
use crate::ui::*;

impl ApiaristView {
    /// 斜杠菜单：输入框以 `/` 开头时在输入框上方列出候选，点一条填入 `/slug `。
    pub(crate) fn render_slash_menu(&self, view: &Entity<Self>) -> AnyElement {
        if !self.slash_open || self.slash_candidates.is_empty() {
            return div().into_any();
        }

        let mut list = div()
            .debug_selector(|| sel::SLASH_MENU.to_string())
            .flex()
            .flex_col()
            .gap_1()
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(BG));

        // 上限 12：内置命令已有 9 条（D3 加 /rewind），再留几位给能力贡献命令——
        // 上限是为了菜单不致过长，不是为了藏条目（藏了 /help 就再也点不到）。
        for (idx, (slug, title, desc)) in self.slash_candidates.iter().take(12).enumerate() {
            let slug = slug.clone();
            let selected = idx == self.slash_selected;
            let id = format!("slash-item-{slug}");
            let sel_id = id.clone();
            let insert_text = format!("/{slug} ");
            let state = self.input_state.clone();
            let view_clone = view.clone();
            // #122：描述另起一行（原型 5017 的 `<small>`）。候选没有描述时不留空行。
            let mut row = div()
                .flex()
                .flex_col()
                .child(SharedString::from(format!("/{slug}  {title}")));
            if !desc.is_empty() {
                row = row.child(
                    div()
                        .text_xs()
                        .text_color(rgb(MUTED))
                        .child(SharedString::from(desc.clone())),
                );
            }

            list = list.child(
                div()
                    .id(id)
                    .debug_selector(move || sel_id)
                    .flex()
                    .items_center()
                    .px_2()
                    .py_1()
                    .bg(if selected { rgb(PANEL) } else { rgb(BG) })
                    .text_color(rgb(TEXT))
                    .child(row)
                    .on_click(move |_, window, cx| {
                        let text = insert_text.clone();
                        cx.update_entity(&state, |st, st_cx| st.set_value(text, window, st_cx));
                        AppContext::update_entity(cx, &view_clone, |this, cx| {
                            this.slash_open = false;
                            cx.notify();
                        });
                    }),
            );
        }

        list.into_any()
    }
}
