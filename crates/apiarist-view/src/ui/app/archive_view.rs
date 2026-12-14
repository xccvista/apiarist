//! 归档视图。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::{json, Value};

use crate::ui::*;

impl ApiaristView {
    /// 归档页：列出 status 为 archived/ended 的会话，提供「恢复」按钮。
    pub(crate) fn render_archive(
        &mut self,
        view: &Entity<Self>,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        let view = view.clone();
        let archived: Vec<Value> = self
            .sessions
            .iter()
            .filter_map(|s| {
                let status = s.status.as_str();
                if status == "archived" || status == "ended" {
                    Some(json!({ "id": s.id, "name": s.name, "status": status }))
                } else {
                    None
                }
            })
            .collect();
        let mut rows: Vec<AnyElement> = Vec::new();
        let archived_count = archived.len();
        if archived.is_empty() {
            rows.push(
                div()
                    .px_4()
                    .py_3()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(TEXT))
                            .child("（暂无归档会话）"),
                    )
                    .child(div().text_xs().text_color(rgb(MUTED)).child(
                        "结束会话后可在会话页左上角「结束当前会话」，结束的会话会落到这里并可恢复",
                    ))
                    .into_any(),
            );
        }
        for item in archived {
            let id = item
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let name = item
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("—")
                .to_string();
            let status = item
                .get("status")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let v = view.clone();
            let rid = id.clone();
            let mv = view.clone();
            let mid = id.clone();
            rows.push(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    // F-C3-05：操作列间距 8px 太容易误点，提到 12px。
                    .gap_3()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .flex_1()
                            .text_sm()
                            .text_color(rgb(TEXT))
                            .child(format!("{name}（{status}）")),
                    )
                    .child(
                        div()
                            .id(format!("archive-manifest-{id}"))
                            .debug_selector(|| format!("archive-manifest-{id}"))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(BORDER))
                            .cursor_pointer()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .on_click(move |_, _, cx| {
                                let sid = mid.clone();
                                AppContext::update_entity(cx, &mv, move |this, cx| {
                                    this.open_asset_manifest_modal(sid, cx);
                                });
                            })
                            .child("资产清单"),
                    )
                    .child(
                        div()
                            .id(format!("archive-reopen-{id}"))
                            .debug_selector(|| format!("archive-reopen-{id}"))
                            .px_2()
                            .py_1()
                            .rounded_md()
                            .border_1()
                            .border_color(rgb(ACCENT))
                            .cursor_pointer()
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &v, |this, cx| {
                                    this.reopen_session(rid.clone(), cx);
                                });
                            })
                            .child("恢复"),
                    )
                    .into_any(),
            );
        }
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .overflow_hidden()
            .bg(rgb(BG))
            // 页头：其它一级页都有标题 + 一句话说明，归档页此前只有一行空态文字，
            // 从 rail 点进来会像「页面没加载」。
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_3()
                    .px_4()
                    .pt_3()
                    .pb_2()
                    .child(
                        div()
                            .text_lg()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from("归档")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(format!(
                                "已结束 / 已归档会话 {archived_count} 条 · 恢复后回到会话列表"
                            ))),
                    ),
            )
            .child(
                div()
                    .id("archive-list")
                    .debug_selector(|| "archive-list".to_string())
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .into_any()
    }
}
