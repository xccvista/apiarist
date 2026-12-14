//! 侧栏这一侧的 tab 状态与渲染：激活哪个文档、详情怎么回填、卡片怎么画。

use chrono::Utc;
use apiarist_core::logging::LogErr;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;
use serde_json::{json, Value};

use crate::field_row;
use crate::ui::*;

use super::doc_side_cards;

impl ApiaristView {
    /// 激活某个文档 tab（传空串表示一个都不剩了）。正文立刻切过去，侧栏详情异步补。
    pub(crate) fn activate_doc_tab(&mut self, asset_id: &str, cx: &mut Context<Self>) {
        if asset_id.is_empty() {
            self.doc.active = None;
            self.doc.detail = None;
            cx.notify();
            return;
        }
        if self.doc.active.as_deref() == Some(asset_id) {
            return;
        }
        self.doc.active = Some(asset_id.to_string());
        self.load_doc_detail(asset_id, cx);
        cx.notify();
    }

    /// 拉这份文档的详情（`asset/get`）给侧栏用。回填时比对 id：详情回来时用户
    /// 已切到别的 tab 就丢掉，免得把上一份的来源挂到这一份上。
    /// 详情拉不到只影响侧栏——正文读的是本地文件，不该被它拖住。
    pub(crate) fn load_doc_detail(&mut self, asset_id: &str, cx: &mut Context<Self>) {
        self.doc.detail = None;
        let client = self.client.clone();
        let id = asset_id.to_string();
        cx.spawn(async move |this, cx| {
            let detail = match client
                .call("asset/get", json!({ "assetId": id.clone() }))
                .await
            {
                Ok(v) => v.get("detail").filter(|d| !d.is_null()).cloned(),
                Err(e) => {
                    Err::<Value, _>(e)
                        .ignore_with_log("文档侧栏详情没取到，侧栏显示「详情未加载」");
                    None
                }
            };
            this.update(cx, |this, cx| {
                if let Some(detail) = detail {
                    if this.doc.active.as_deref() == Some(id.as_str()) {
                        this.doc.detail = Some((id, detail));
                    }
                }
                cx.notify();
            })
            .ignore_with_log("文档侧栏详情回填时视图已释放");
        })
        .detach();
    }

    /// 渲染文档区侧栏。侧栏只在有激活文档时出现；资产行没到位时给一句实话。
    pub(crate) fn render_doc_side(&self, _cx: &mut Context<Self>) -> AnyElement {
        let Some(id) = self.doc.active.clone() else {
            return div().into_any();
        };
        let row = self
            .assets
            .iter()
            .find(|a| a.get("id").and_then(|v| v.as_str()) == Some(id.as_str()))
            .cloned();
        let detail = self
            .doc
            .detail
            .as_ref()
            .filter(|(detail_id, _)| *detail_id == id)
            .map(|(_, value)| value.clone());
        let cards = doc_side_cards(row.as_ref(), detail.as_ref(), Utc::now());
        if cards.is_empty() {
            return div()
                .w(px(280.))
                .flex_shrink_0()
                .p_2()
                .text_xs()
                .text_color(rgb(MUTED))
                .child("资产清单里还没有这份文档，等内核返回后这里会显示来源与引用")
                .into_any();
        }
        let nodes: Vec<AnyElement> = cards
            .into_iter()
            .map(|card| {
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .p_2()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(BORDER))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(SharedString::from(card.title)),
                    )
                    .children(
                        card.rows
                            .into_iter()
                            .map(|(label, value)| field_row(&label, value)),
                    )
                    .into_any()
            })
            .collect();
        div()
            .id("doc-side")
            .debug_selector(|| "doc-side".to_string())
            .w(px(280.))
            .flex_shrink_0()
            .flex()
            .flex_col()
            .gap_2()
            .p_2()
            .min_h(px(0.))
            .overflow_y_scroll()
            .children(nodes)
            .into_any()
    }
}
