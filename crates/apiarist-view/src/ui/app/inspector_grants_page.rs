//! 检查器「授权」页：本会话的授权记忆，可逐条撤销。

use gpui_kit::StatefulInteractiveElement;
use serde_json::json;

use super::inspector_data::grant_label;
use crate::ui::*;

impl ApiaristView {
    pub(crate) fn inspector_revoke_grant(&mut self, grant_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "permission/revoke",
                    json!({ "grantId": grant_id, "reason": "会话检查器撤销" }),
                )
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(_) => this.status = "已撤销该条授权记忆".to_string(),
                    Err(e) => this.status = format!("撤销授权失败：{e}"),
                }
                this.reload_inspector_tab("grants", cx);
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn render_grants_page(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let mut out: Vec<AnyElement> = Vec::new();
        if self.inspector.grants.is_empty() {
            out.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child("本会话暂无授权记忆。")
                    .into_any(),
            );
        }
        for g in &self.inspector.grants {
            let id = g
                .get("id")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let label = grant_label(g);
            let revoke_view = view.clone();
            let revoke_id = id.clone();
            out.push(
                div()
                    .id(format!("insp-grant-{id}"))
                    .debug_selector(|| format!("insp-grant-{id}"))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .bg(rgb(PANEL))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from(label)),
                    )
                    .child(
                        div()
                            .id(format!("insp-revoke-{revoke_id}"))
                            .debug_selector(|| format!("insp-revoke-{revoke_id}"))
                            .text_xs()
                            .text_color(rgb(DANGER))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &revoke_view, |this, cx| {
                                    this.inspector_revoke_grant(revoke_id.clone(), cx);
                                });
                            })
                            .child("撤销"),
                    )
                    .into_any(),
            );
        }
        out.push(
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child("目录外访问按路径前缀记忆，脚本/环境变量按类别记忆，MCP 按单个 server__tool 记忆；仅本会话有效。")
                .into_any(),
        );
        out
    }
}
