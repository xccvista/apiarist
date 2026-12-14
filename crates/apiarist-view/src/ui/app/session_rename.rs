//! 会话重命名：弹窗渲染与 `_apiarist/session/rename` 提交。
//!
//! 原型的头部铅笔入口只改标题，不动工作目录、项目或授权记忆；内核端点与 CLI
//! 早已就绪，这里只补 GUI 接线。

use gpui_kit::component::input::Input;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::json;

use crate::ui::*;

/// 名称校验：只拒绝空白名，不做长度与字符限制（与内核口径一致）。
pub(crate) fn rename_input_error(name: &str) -> Option<&'static str> {
    if name.trim().is_empty() {
        Some("会话名称不能为空")
    } else {
        None
    }
}

impl ApiaristView {
    /// 打开重命名弹窗：把当前标题预填进输入框（每次打开都覆盖旧值）。
    pub(crate) fn open_rename_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sid) = self.selected.clone() else {
            self.status = "请先选择一个会话".into();
            cx.notify();
            return;
        };
        let name = self
            .sessions
            .iter()
            .find(|s| s.id == sid)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        let state = self.rename_name.clone();
        cx.update_entity(&state, |st, st_cx| st.set_value(name, window, st_cx));
        self.modal = Some(ModalKind::RenameSession);
        cx.notify();
    }

    /// 「重命名会话」弹窗：输入框 + 字段级错误 + 取消/保存。
    pub(crate) fn render_rename_session(&self, view: &Entity<Self>) -> AnyElement {
        let cancel_view = view.clone();
        let save_view = view.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(div().text_sm().text_color(rgb(TEXT)).child("重命名会话"))
            .child(Input::new(&self.rename_name).w_full())
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("保存后只改标题，工作目录与授权记忆不变。"),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(div().flex_1())
                    .child(
                        div()
                            .id("rename-session-cancel")
                            .debug_selector(|| "rename-session-cancel".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &cancel_view, |this, cx| {
                                    this.close_modal(cx);
                                });
                            })
                            .child("取消"),
                    )
                    .child(
                        div()
                            .id("rename-session-save")
                            .debug_selector(|| "rename-session-save".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(ACCENT))
                            .text_xs()
                            .text_color(rgb(PANEL))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &save_view, |this, cx| {
                                    this.submit_rename_session(cx);
                                });
                            })
                            .child("保存"),
                    ),
            )
            .into_any()
    }

    /// 提交重命名：成功后立即改本地会话名，再按内核快照刷新。
    pub(crate) fn submit_rename_session(&mut self, cx: &mut Context<Self>) {
        let Some(sid) = self.selected.clone() else {
            self.status = "请先选择一个会话".into();
            cx.notify();
            return;
        };
        let name = self.rename_name.read(cx).value().trim().to_string();
        if let Some(error) = rename_input_error(&name) {
            self.status = format!("重命名失败：{error}");
            cx.notify();
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "_apiarist/session/rename",
                    json!({ "sessionId": sid, "name": name }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    if let Some(s) = this.sessions.iter_mut().find(|s| s.id == sid) {
                        s.name = name.clone();
                    }
                    this.status = format!("会话已重命名为「{name}」");
                    this.close_modal(cx);
                    this.refresh_sessions(false, cx);
                }
                Err(e) => this.status = format!("重命名失败：{e}"),
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use crate::ui::app::session_rename::rename_input_error;

    #[test]
    fn rename_rejects_empty_and_whitespace_names() {
        assert_eq!(rename_input_error(""), Some("会话名称不能为空"));
        assert_eq!(rename_input_error("   \t\n"), Some("会话名称不能为空"));
    }

    #[test]
    fn rename_accepts_trimmed_names() {
        assert_eq!(rename_input_error("  会话 A  "), None);
    }
}
