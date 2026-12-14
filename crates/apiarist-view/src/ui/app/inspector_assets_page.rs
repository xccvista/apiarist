//! 检查器「资产」页：按成果 / 临时分组，支持保留、归档与打开资产抽屉。
//!
//! 原型要求会话内即可处理资产，而不是跳到一级「资产」视图；这里直接复用
//! 内核 `asset/list` / `asset/preserve` / `asset/archive`，与资产页同一口径。

use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::json;
use serde_json::Value;

use super::inspector_data::split_assets;
use crate::ui::*;

impl ApiaristView {
    pub(crate) fn inspector_asset_action(
        &mut self,
        id: String,
        action: &'static str,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client.call(action, json!({ "assetId": id })).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(_) => {
                        this.status = if action == "asset/preserve" {
                            "已保留为成果资产".to_string()
                        } else {
                            "已移入冷归档".to_string()
                        };
                    }
                    Err(e) => this.status = format!("资产操作失败：{e}"),
                }
                this.reload_inspector_tab("assets", cx);
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn open_inspector_asset(&mut self, id: String, cx: &mut Context<Self>) {
        self.asset_selected.clear();
        self.asset_selected.insert(id.clone());
        // F6 收口：此路径绕过 set_view 切视图，残留文案（「等待授权：…」等）
        // 需与 set_view 同口径清掉，状态栏才不会停在上一个动作的旧话术上。
        if self.view != shell::View::Assets {
            self.status = "已切换视图".into();
        }
        self.view = shell::View::Assets;
        self.load_assets(cx);
        cx.notify();
    }

    pub(crate) fn render_assets_page(&self, view: &Entity<Self>) -> Vec<AnyElement> {
        let (artifacts, scratch) = split_assets(&self.inspector.assets);
        let mut out = vec![section("成果 ARTIFACT · 免淘汰")];
        if artifacts.is_empty() {
            out.push(empty("暂无 · 引用命中或显式保留后升级"));
        }
        for a in artifacts {
            out.push(self.asset_row(a, view, false));
        }
        out.push(section("临时 SCRATCH · 会话结束转冷归档"));
        if scratch.is_empty() {
            out.push(empty("暂无临时资产"));
        }
        for a in scratch {
            out.push(self.asset_row(a, view, true));
        }
        out.push(
            div()
                .text_xs()
                .text_color(rgb(MUTED))
                .child("临时产物强制落在会话目录；会话结束默认全留，只转冷归档，不做删 / 留判定。")
                .into_any(),
        );
        out
    }

    fn asset_row(&self, a: Value, view: &Entity<Self>, scratch: bool) -> AnyElement {
        let id = a
            .get("id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let name = a
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("（未命名）");
        let meta = match a.get("size").and_then(|v| v.as_i64()) {
            Some(n) => format!("{n} B"),
            None => "—".to_string(),
        };
        let open_view = view.clone();
        let open_id = id.clone();
        let mut row = div()
            .id(format!("insp-asset-{id}"))
            .debug_selector(|| format!("insp-asset-{id}"))
            .flex()
            .flex_col()
            .gap_1()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(PANEL))
            .cursor_pointer()
            .on_click(move |_, _, cx| {
                AppContext::update_entity(cx, &open_view, |this, cx| {
                    this.open_inspector_asset(open_id.clone(), cx);
                });
            })
            .child(
                div()
                    .text_xs()
                    .text_color(rgb(TEXT))
                    .child(SharedString::from(name.to_string())),
            )
            .child(div().text_xs().text_color(rgb(MUTED)).child(meta));
        if scratch {
            let keep_view = view.clone();
            let keep_id = id.clone();
            let archive_view = view.clone();
            let archive_id = id.clone();
            row = row.child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        div()
                            .id(format!("insp-keep-{keep_id}"))
                            .debug_selector(|| format!("insp-keep-{keep_id}"))
                            .text_xs()
                            .text_color(rgb(ACCENT))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &keep_view, |this, cx| {
                                    this.inspector_asset_action(
                                        keep_id.clone(),
                                        "asset/preserve",
                                        cx,
                                    )
                                });
                            })
                            .child("保留为成果"),
                    )
                    .child(
                        div()
                            .id(format!("insp-archive-{archive_id}"))
                            .debug_selector(|| format!("insp-archive-{archive_id}"))
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                AppContext::update_entity(cx, &archive_view, |this, cx| {
                                    this.inspector_asset_action(
                                        archive_id.clone(),
                                        "asset/archive",
                                        cx,
                                    )
                                });
                            })
                            .child("归档"),
                    ),
            );
        }
        row.into_any()
    }
}

fn section(text: &str) -> AnyElement {
    div()
        .text_xs()
        .font_weight(FontWeight::BOLD)
        .text_color(rgb(ACCENT))
        .child(SharedString::from(text.to_string()))
        .into_any()
}

fn empty(text: &str) -> AnyElement {
    div()
        .text_xs()
        .text_color(rgb(MUTED))
        .child(SharedString::from(text.to_string()))
        .into_any()
}
