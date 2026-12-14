//! 浮层渲染：命令面板、模态框、新建会话。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use crate::ui::*;

impl ApiaristView {
    /// 渲染命令面板浮层（Ctrl+K）：查询 + 结果列表，点击结果切换视图。
    pub(crate) fn render_palette(&mut self, view: &Entity<Self>) -> AnyElement {
        if !self.palette.open {
            return div().into_any();
        }
        let all_items = self.palette_items();
        let items = palette::filter_items(&self.palette.query, &all_items);
        let selected = if items.is_empty() {
            0
        } else {
            self.palette.selected.min(items.len() - 1)
        };
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, item) in items.iter().enumerate() {
            let action = item.action.clone();
            let v = view.clone();
            let active = i == selected;
            rows.push(
                div()
                    .id(format!("palette-item-{i}"))
                    .debug_selector(|| format!("palette-item-{i}"))
                    .px_3()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(if active { USER_BUBBLE } else { BG }))
                    .cursor_pointer()
                    .text_xs()
                    .text_color(rgb(TEXT))
                    .on_click(move |_, window, cx| {
                        AppContext::update_entity(cx, &v, |this, cx| {
                            let done = this.run_palette_action(action.clone(), window, cx);
                            if done {
                                this.palette.open = false;
                            }
                            cx.notify();
                        });
                    })
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(SharedString::from(item.title.clone()))
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child(SharedString::from(item.source.clone())),
                            ),
                    )
                    .into_any(),
            );
        }
        // A2：居中原型是「遮罩 + 居中面板」，不是挤在主体后面的普通子节点。
        let close_view = view.clone();
        let panel = div()
            .w(px(640.))
            .p_3()
            .rounded_md()
            .border_1()
            .border_color(rgb(BORDER))
            .bg(rgb(PANEL))
            .flex()
            .flex_col()
            .gap_1()
            // 面板内按下不能冒泡到遮罩，否则点结果行会立刻把面板关掉。
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().text_xs().text_color(rgb(MUTED)).child(format!(
                "命令面板：{} · {} 条（右侧为来源）",
                self.palette.query,
                items.len()
            )))
            // #100：会话跳转条目让面板条目数随会话增长，列表必须能滚，否则长列表会把
            // 居中面板撑出屏幕（原型 .pal-box 是 max-height:60vh + .pal-list overflow-y:auto）。
            .child(
                div()
                    .id("palette-list")
                    .debug_selector(|| "palette-list".to_string())
                    .flex()
                    .flex_col()
                    .gap_1()
                    .max_h(px(420.))
                    .overflow_y_scroll()
                    .children(rows),
            );
        div()
            .id("palette-scrim")
            .debug_selector(|| "palette-scrim".to_string())
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000066))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                AppContext::update_entity(cx, &close_view, |this, cx| {
                    this.palette.open = false;
                    cx.notify();
                });
            })
            .child(panel)
            .into_any()
    }

    /// 模态层骨架：遮罩 + 居中卡片。视觉与命令面板同源（`render_palette`）。
    ///
    /// 只有一层：`ModalKind` 决定内容，同一时刻不会叠两个弹窗。Esc 与点遮罩都能关
    /// （Esc 在 `palette_interceptor` 里拦，优先级高于命令面板）。
    pub(crate) fn render_modal(&mut self, view: &Entity<Self>) -> AnyElement {
        let Some(kind) = self.modal else {
            return div().into_any();
        };
        let close_view = view.clone();
        let body = self.render_modal_body(kind, view);
        div()
            .id("modal-scrim")
            .debug_selector(|| "modal-scrim".to_string())
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000066))
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                AppContext::update_entity(cx, &close_view, |this, cx| {
                    this.close_modal(cx);
                });
            })
            .child(
                div()
                    .id("modal-card")
                    .debug_selector(|| "modal-card".to_string())
                    .w(px(720.))
                    .p_4()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .bg(rgb(PANEL))
                    .flex()
                    .flex_col()
                    .gap_2()
                    // 卡片内按下不能冒泡到遮罩，否则点输入框/按钮会顺手把弹窗关掉。
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(body),
            )
            .into_any()
    }

    /// 模态内容分派。各分支的内容分别由 B3（项目切换）/ C1b（新建会话）/
    /// C2（改绑目录）接入，未接入前给一行占位而不是空白。
    pub(crate) fn render_modal_body(&mut self, kind: ModalKind, view: &Entity<Self>) -> AnyElement {
        match kind {
            ModalKind::ProjectSwitch => self.render_project_switch(view),
            ModalKind::NewSession => self.render_new_session(view),
            ModalKind::RebindDir => self.render_rebind_dir(view),
            ModalKind::RebindProjectDir => self.render_rebind_project_dir(view),
            ModalKind::EndSession => self.render_end_session_modal(view),
            ModalKind::RenameSession => self.render_rename_session(view),
            ModalKind::SwitchModel => self.render_switch_model(view),
            ModalKind::About => self.render_about(view),
            ModalKind::SpecPicker => self.render_spec_picker(view),
            ModalKind::AssetManifest => self.render_asset_manifest(view),
            ModalKind::ChangesPreview => self.render_changes_preview(view),
            ModalKind::KnSnapshotAction => self.render_kn_confirm(view),
        }
    }
}
