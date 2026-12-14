//! 行业面板的数据加载与页签切换（pack 列表/详情/链路、当前 pack 选择）。
//!
//! 与 `industry_toolgen` 分开：那边是「发起工具生成并试用」，这边只负责
//! 把内核数据取回来填进面板状态。

use serde_json::json;

use crate::ui::*;
use crate::*;

impl ApiaristView {
    pub(crate) fn refresh_industry(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let contract = client.call("industry/contract", json!({})).await;
            let packs = client
                .call("industry/list", json!({ "includeDeleted": true }))
                .await;
            let projects = client.call("project/list", json!({})).await;
            this.update(cx, |this, cx| {
                if let Ok(v) = contract {
                    this.ind_contract = v["contract"].clone();
                }
                if let Ok(v) = packs {
                    this.ind_packs = v["packs"].as_array().cloned().unwrap_or_default();
                    let still = this.ind_selected_pack.as_ref().is_some_and(|id| {
                        this.ind_packs
                            .iter()
                            .any(|p| p["id"].as_str() == Some(id.as_str()))
                    });
                    if !still {
                        this.ind_selected_pack = this
                            .ind_packs
                            .iter()
                            .find(|p| !p["deleted"].as_bool().unwrap_or(false))
                            .and_then(|p| p["id"].as_str())
                            .map(str::to_string);
                    }
                }
                if let Ok(v) = &projects {
                    this.projects = parse_projects(v);
                    if let Some(id) = v.get("activeProjectId").and_then(|v| v.as_str()) {
                        this.active_project = id.to_string();
                    }
                }
                this.load_ind_detail(cx);
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn load_ind_detail(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let Some(pack) = self.ind_selected_pack.clone() else {
            self.ind_detail = None;
            return;
        };
        cx.spawn(async move |this, cx| {
            let r = client.call("industry/get", json!({ "packId": pack })).await;
            this.update(cx, |this, _cx| {
                if let Ok(v) = r {
                    this.ind_detail = Some(v);
                } else {
                    this.ind_detail = None;
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn set_ind_tab(&mut self, tab: &'static str, cx: &mut Context<Self>) {
        self.ind_tab = tab.to_string();
        match tab {
            "packs" => self.refresh_industry(cx),
            "chain" => {
                self.refresh_knowledge(cx);
                self.load_ind_chain(cx);
            }
            _ => cx.notify(),
        }
    }

    /// 读取当前需求的 8 段链路投影；行业页链路页签与切换需求时调用。
    pub(crate) fn load_ind_chain(&mut self, cx: &mut Context<Self>) {
        let spec = self.kn_selected_spec.clone();
        if spec.is_empty() {
            self.ind_chain = None;
            self.ind_chain_spec.clear();
            cx.notify();
            return;
        }
        let client = self.client.clone();
        let target = spec.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("chain/projection", json!({ "specId": spec }))
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        this.ind_chain = Some(v["projection"].clone());
                        this.ind_chain_spec = target;
                    }
                    Err(_) => {
                        this.ind_chain = None;
                        this.ind_chain_spec.clear();
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn select_ind_pack(&mut self, pack_id: String, cx: &mut Context<Self>) {
        self.ind_selected_pack = Some(pack_id.clone());
        // F-C3-08：选中行业包时状态栏刷成浏览态，消除上一动作（如绑定）的残留文案。
        // 详情是异步回包，rev 以列表快照为准（拿不到就只报包名）。
        let pack = self
            .ind_packs
            .iter()
            .find(|p| p["id"].as_str() == Some(pack_id.as_str()));
        match pack.and_then(|p| p["name"].as_str()) {
            Some(name) => self.status = format!("正在浏览行业包 {name}"),
            None => self.status = format!("正在浏览行业包 {pack_id}"),
        }
        self.load_ind_detail(cx);
        cx.notify();
    }
}
