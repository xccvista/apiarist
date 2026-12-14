//! 归档会话的资产清单弹窗（#87）：说清「归档后还剩什么」。
//!
//! 数据走现成的 `asset/list` 按 `sessionId` 过滤（不带 `state` = 全量），入口在归档视图的
//! 归档卡上；「恢复会话」复用归档卡同一个 `reopen_session`，不新增 RPC 方法名。

use serde_json::{json, Value};

use crate::ui::asset_format::{asset_state_label, fmt_size};
use crate::ui::*;

impl ApiaristView {
    /// 打开资产清单弹窗：先记下会话，再按 sessionId 拉一次全量资产。
    pub(crate) fn open_asset_manifest_modal(&mut self, session_id: String, cx: &mut Context<Self>) {
        self.overlay.manifest_session = session_id;
        self.overlay.manifest_assets.clear();
        self.load_asset_manifest(cx);
        self.modal = Some(ModalKind::AssetManifest);
        cx.notify();
    }

    pub(crate) fn load_asset_manifest(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let project = self.active_project.clone();
        let session = self.overlay.manifest_session.clone();
        self.overlay.manifest_loading = true;
        cx.spawn(async move |this, cx| {
            let mut params = json!({});
            if !project.is_empty() {
                params["projectId"] = json!(project);
            }
            if !session.is_empty() {
                params["sessionId"] = json!(session);
            }
            let replied = client.call("asset/list", params).await;
            this.update(cx, |this, cx| {
                this.overlay.manifest_loading = false;
                match replied {
                    Ok(v) => {
                        this.overlay.manifest_assets = v
                            .get("assets")
                            .and_then(Value::as_array)
                            .cloned()
                            .unwrap_or_default();
                    }
                    Err(e) => {
                        this.overlay.manifest_assets.clear();
                        this.status = format!("资产清单读取失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 清单行：名称 / 类型 · 状态 / 大小。
    pub(crate) fn render_asset_manifest(&self, view: &Entity<Self>) -> AnyElement {
        let mut rows: Vec<AnyElement> = Vec::new();
        for (i, a) in self.overlay.manifest_assets.iter().enumerate() {
            let name = a
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or("（未命名）");
            let kind = a.get("kind").and_then(Value::as_str).unwrap_or("资产");
            let state = a.get("state").and_then(Value::as_str).unwrap_or("");
            let size = a.get("size").and_then(Value::as_i64).unwrap_or(0).max(0) as u64;
            rows.push(
                div()
                    .id(format!("asset-manifest-row-{i}"))
                    .debug_selector(|| format!("asset-manifest-row-{i}"))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .child(
                        div()
                            .flex_1()
                            .text_xs()
                            .text_color(rgb(TEXT))
                            .child(SharedString::from(name)),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(format!(
                                "{} · {}",
                                kind,
                                asset_state_label(state)
                            ))),
                    )
                    .child(div().text_xs().text_color(rgb(MUTED)).child(fmt_size(size)))
                    .into_any(),
            );
        }
        if rows.is_empty() {
            let hint = if self.overlay.manifest_loading {
                "正在读取资产清单…"
            } else {
                "该会话没有登记过资产：归档只保留历史消息与快照。"
            };
            rows.push(
                div()
                    .text_xs()
                    .text_color(rgb(MUTED))
                    .child(hint)
                    .into_any(),
            );
        }
        let close_view = view.clone();
        let reopen_view = view.clone();
        let reopen_id = self.overlay.manifest_session.clone();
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
                    .child(
                        div()
                            .text_sm()
                            .text_color(rgb(TEXT))
                            .child("归档会话的资产清单"),
                    )
                    .child(
                        div()
                            .id("asset-manifest-close")
                            .debug_selector(|| "asset-manifest-close".to_string())
                            // F-C3-05：关闭钮此前只有横向内边距，命中高度不足
                            // （实测 31×19.5）——补 py_1 与仓内其它按钮同高。
                            .px_2()
                            .py_1()
                            .whitespace_nowrap()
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
            .children(rows)
            .child(div().text_xs().text_color(rgb(MUTED)).child(
                "归档不删除成果：临时资产转为已归档、成果资产仍可读取与引用，恢复会话后继续可用。",
            ))
            .child(
                div().flex().justify_end().child(
                    div()
                        .id("asset-manifest-reopen")
                        .debug_selector(|| "asset-manifest-reopen".to_string())
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(ACCENT))
                        .cursor_pointer()
                        .text_xs()
                        .text_color(rgb(ACCENT))
                        .on_click(move |_, _, cx| {
                            let sid = reopen_id.clone();
                            AppContext::update_entity(cx, &reopen_view, |this, cx| {
                                this.close_modal(cx);
                                this.reopen_session(sid, cx);
                            });
                        })
                        .child("恢复会话"),
                ),
            )
            .into_any()
    }
}
