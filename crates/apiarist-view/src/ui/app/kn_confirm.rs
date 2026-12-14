//! 知识页派生动作的确认弹窗（G12 机制层）。
//!
//! 原型把「锁定派生 / 重新派生 / 撤销锁定」都列为弹窗（prototype 2507-2508）：
//! 三个动作都会改写账本水位，点下去之前先问一句。本模块只负责「问一句」，
//! 真正的 RPC 仍在 knowledge_card.rs（`kn_lock` / `kn_revoke`）。

use crate::ui::*;

impl ApiaristView {
    /// 知识页派生动作确认弹窗：标题（动作名 + 关闭）/ 后果说明 / 取消 + 确认。
    ///
    /// 确认按钮按 `overlay.kn_confirm.action` 分派到已存在的 `kn_lock` / `kn_revoke`，
    /// 调完统一 `close_modal`；本方法不发任何新 RPC。
    pub(crate) fn render_kn_confirm(&self, view: &Entity<Self>) -> AnyElement {
        let Some(k) = self.overlay.kn_confirm.as_ref() else {
            // 弹窗打开时 kn_confirm 必被写入；这里兜底给一行占位而不是空白。
            return div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child("待确认的派生动作缺失。")
                .into_any();
        };
        let seq = k.seq;
        let title = match k.action.as_str() {
            "lock" => "锁定派生",
            "regenerate" => "重新派生",
            "revoke" => "撤销锁定",
            _ => "派生动作",
        };
        let desc = match k.action.as_str() {
            "lock" => {
                "把当前源文档与知识卡固定成一份只读快照，记录 seq 水位与 hash。源文档仍可继续编辑。"
                    .to_string()
            }
            "regenerate" => format!(
                "源文档有新改动，重新派生会推进 seq 水位；当前定稿 seq {seq} 标记为已被替代，历史全部保留。"
            ),
            "revoke" => format!(
                "撤销只解除锁定，不删除快照（seq {seq} 转为历史）。源文档可继续编辑并重新派生。"
            ),
            _ => "该派生动作会改写账本水位，请确认后继续。".to_string(),
        };
        let close_view = view.clone();
        let cancel_view = view.clone();
        let ok_view = view.clone();
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(div().text_sm().text_color(rgb(TEXT)).child(title))
                    .child(
                        div()
                            .id("kn-confirm-close")
                            .debug_selector(|| "kn-confirm-close".to_string())
                            .px_2()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &close_view, |this, cx| {
                                    this.close_modal(cx);
                                });
                            })
                            .child("关闭"),
                    ),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(SharedString::from(desc)),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .justify_end()
                    .child(
                        div()
                            .id("kn-confirm-cancel")
                            .debug_selector(|| "kn-confirm-cancel".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(PANEL))
                            .border_1()
                            .border_color(rgb(BORDER))
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &cancel_view, |this, cx| {
                                    this.close_modal(cx);
                                });
                            })
                            .child(SharedString::from("取消"))
                            .into_any(),
                    )
                    .child(
                        div()
                            .id("kn-confirm-ok")
                            .debug_selector(|| "kn-confirm-ok".to_string())
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .bg(rgb(ACCENT))
                            .text_xs()
                            .text_color(rgb(0xffffff))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &ok_view, |this, cx| {
                                    match this.overlay.kn_confirm.as_ref().map(|k| k.action.clone())
                                    {
                                        Some(a) if a == "revoke" => {
                                            if let Some(k) = this.overlay.kn_confirm.as_ref() {
                                                this.kn_revoke(k.snapshot_id.clone(), cx);
                                            }
                                        }
                                        Some(a) if a == "regenerate" => this.kn_lock(true, cx),
                                        _ => this.kn_lock(false, cx),
                                    }
                                    this.close_modal(cx);
                                });
                            })
                            .child(SharedString::from("确认"))
                            .into_any(),
                    ),
            )
            .into_any()
    }
}
