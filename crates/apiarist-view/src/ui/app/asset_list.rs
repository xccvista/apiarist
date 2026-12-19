//! 资产列表浏览（list/get、项目列表、筛选/选择/范围）。

use serde_json::{json, Value};
use std::collections::HashSet;

use crate::ui::*;
use apiarist_core::logging::LogErr;

impl ApiaristView {
    pub(crate) fn refresh_assets(&mut self, cx: &mut Context<Self>) {
        let project_ticket = self.reader.project_request;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let projects = client.call("project/list", json!({})).await;
            this.update(cx, |this, cx| {
                if project_ticket != this.reader.project_request {
                    return;
                }
                if let Ok(v) = &projects {
                    this.apply_project_list(v, cx);
                }
                this.load_assets(cx);
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn load_assets(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let project = self.active_project.clone();
        let filter = self.asset_filter.clone();
        let session = self.asset_session.clone();
        let query = self.asset_query.read(cx).value().trim().to_string();
        let kind = self.asset_kind.clone();
        let selected: Option<String> = if self.asset_selected.len() == 1 {
            self.asset_selected.iter().next().cloned()
        } else {
            None
        };
        let project_ticket = self.reader.project_request;
        cx.spawn(async move |this, cx| {
            let mut params = json!({});
            if !project.is_empty() {
                params["projectId"] = json!(project);
            }
            if filter != "all" {
                params["state"] = json!(filter);
            }
            if !session.is_empty() {
                params["sessionId"] = json!(session);
            }
            if !query.is_empty() {
                params["query"] = json!(query);
            }
            if kind != "all" {
                params["kind"] = json!(kind);
            }
            let listed = client.call("asset/list", params).await;
            let detail = match (&selected, &listed) {
                (Some(id), Ok(_)) => client
                    .call("asset/get", json!({ "assetId": id }))
                    .await
                    .ok(),
                _ => None,
            };
            this.update(cx, |this, _cx| {
                if project_ticket != this.reader.project_request || this.active_project != project {
                    return;
                }
                match listed {
                    Ok(v) => {
                        this.assets = v["assets"].as_array().cloned().unwrap_or_default();
                        match this.asset_sort.as_str() {
                            "size" => this.assets.sort_by_key(|a| {
                                std::cmp::Reverse(
                                    a.get("size").and_then(|v| v.as_i64()).unwrap_or(0),
                                )
                            }),
                            "name" => this.assets.sort_by_key(|a| {
                                a.get("name")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("")
                                    .to_string()
                            }),
                            _ => {}
                        }
                        this.asset_stats = v["stats"].clone();
                        this.asset_detail = detail.and_then(|d| d.get("detail").cloned());
                        if this.asset_detail.is_none() {
                            this.asset_detail = None;
                        }
                        let ids: HashSet<String> = this
                            .assets
                            .iter()
                            .filter_map(|a| a["id"].as_str().map(|s| s.to_string()))
                            .collect();
                        this.asset_selected.retain(|id| ids.contains(id));
                    }
                    Err(e) => this.status = format!("读取资产失败：{e}"),
                }
            })
            .ignore_with_log("项目数据返回时窗口已关闭");
        })
        .detach();
    }

    pub(crate) fn select_asset(&mut self, id: String, cx: &mut Context<Self>) {
        if !self.asset_selected.remove(&id) {
            self.asset_selected.insert(id);
        }
        self.load_assets(cx);
    }

    pub(crate) fn set_asset_filter(&mut self, state: &'static str, cx: &mut Context<Self>) {
        self.asset_filter = state.to_string();
        self.asset_selected.clear();
        self.asset_detail = None;
        self.asset_page = 0;
        self.load_assets(cx);
    }

    /// 按会话筛选：空串表示「全部会话」。
    pub(crate) fn set_asset_session(&mut self, session_id: String, cx: &mut Context<Self>) {
        if self.asset_session == session_id {
            return;
        }
        self.asset_session = session_id;
        self.asset_selected.clear();
        self.asset_detail = None;
        self.asset_page = 0;
        self.load_assets(cx);
    }

    /// 归档节点下资产只读：资产本身冷归档/回收/墓碑，或所属会话已结束。
    pub(crate) fn asset_readonly(&self, asset: &Value) -> bool {
        let state = asset["state"].as_str().unwrap_or("");
        let state_readonly = matches!(state, "archived" | "deleted" | "tombstone");
        let session_ended = asset["session_id"]
            .as_str()
            .map(|sid| !sid.is_empty() && self.session_is_ended(sid))
            .unwrap_or(false);
        state_readonly || session_ended
    }

    /// 树节点点击：同时切换会话范围与归档筛选，只发一次列表请求。
    pub(crate) fn select_asset_scope(
        &mut self,
        session_id: String,
        archived: bool,
        cx: &mut Context<Self>,
    ) {
        self.asset_filter = if archived {
            "archived".into()
        } else {
            "all".into()
        };
        self.asset_session = session_id;
        self.asset_selected.clear();
        self.asset_detail = None;
        self.asset_page = 0;
        self.load_assets(cx);
    }

    #[allow(dead_code)]
    pub(crate) fn on_asset_session_selected(&mut self, session_id: String, cx: &mut Context<Self>) {
        self.set_asset_session(session_id, cx);
    }

    /// 当前 assets 去重后的 session_id 列表（按首次出现顺序），供「按会话」下拉使用。
    pub(crate) fn asset_session_options(&self) -> Vec<(String, String)> {
        let mut seen: HashSet<String> = HashSet::new();
        let mut out = Vec::new();
        for a in &self.assets {
            if let Some(sid) = a.get("session_id").and_then(|v| v.as_str()) {
                if sid.is_empty() || !seen.insert(sid.to_string()) {
                    continue;
                }
                let short = if sid.len() > 8 {
                    sid[..8].to_string()
                } else {
                    sid.to_string()
                };
                out.push((sid.to_string(), short));
            }
        }
        out
    }
}
