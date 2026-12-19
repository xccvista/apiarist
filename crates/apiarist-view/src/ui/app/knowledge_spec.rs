//! 知识规格的创建/列表/选择与快照、来源列表刷新。

use serde_json::json;

use crate::ui::*;
use crate::*;

impl ApiaristView {
    /// 检查器只在会话视图、未被用户折叠、且视口足够宽时显示（V2.20：<1180px 收起）。
    pub(crate) fn inspector_visible(&self) -> bool {
        self.view == shell::View::Sessions
            && !self.overlay.insp_collapsed
            && shell::inspector_visible_at(self.viewport_w)
    }

    // -- 视图态（R9 / R12） --------------------------------------------------

    /// 首次连接才走全量快照；重连不走这里，避免把用户正在看的页面整页重置。
    pub(crate) fn refresh_all_snapshots(&mut self, cx: &mut Context<Self>) {
        self.refresh_endpoints(cx);
        self.load_projects(true, cx);
        // 启动即装配一次：插件视图贡献点在会话/资产/收件箱页也要可见。
        self.refresh_capabilities(cx);
        self.load_persisted_state(cx);
    }

    pub(crate) fn refresh_knowledge(&mut self, cx: &mut Context<Self>) {
        if self.on_chain() {
            self.intake.clear_rows();
            self.ind_chain = None;
        }
        self.reader.selection += 1;
        let ticket = self.reader.selection;
        self.reader.invalidate();
        cx.notify();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let projects = client.call("project/list", json!({})).await;
            let project = projects
                .as_ref()
                .ok()
                .and_then(|v| v.get("activeProjectId"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let params = if project.is_empty() {
                json!({})
            } else {
                json!({ "projectId": project })
            };
            let summary = client.call("knowledge/summary", params).await;
            this.update(cx, |this, cx| {
                if ticket != this.reader.selection {
                    return;
                }
                if projects.is_err()
                    || summary.is_err()
                    || (project.is_empty()
                        && (this.view == shell::View::Knowledge || this.on_chain()))
                {
                    this.clear_knowledge();
                    this.reader.page = json!({"error":"知识列表未刷新"});
                    cx.notify();
                    return;
                }
                if let Ok(v) = &projects {
                    this.projects = parse_projects(v);
                }
                if !project.is_empty() && this.active_project != project {
                    this.enter_project(project, cx);
                    this.refresh_sessions(false, cx);
                }
                if let Ok(v) = summary {
                    this.kn_summary = v["summary"].clone();
                    this.kn_specs = v["summary"]["specs"]
                        .as_array()
                        .cloned()
                        .unwrap_or_default();
                    let still_there = this
                        .kn_specs
                        .iter()
                        .any(|s| s["id"].as_str() == Some(this.kn_selected_spec.as_str()));
                    if !still_there {
                        this.kn_selected_spec = this
                            .kn_specs
                            .first()
                            .and_then(|s| s["id"].as_str())
                            .unwrap_or("")
                            .to_string();
                        this.kn_selected_snapshot = None;
                        this.kn_detail = None;
                    }
                }
                this.load_kn_spec(cx);
                if this.on_chain() {
                    this.load_ind_chain(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn load_kn_spec(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        self.reader.detail += 1;
        let ticket = self.reader.detail;
        if self.view == shell::View::Knowledge {
            self.read_current(cx);
        }
        let spec = self.kn_selected_spec.clone();
        let current = self.kn_selected_snapshot.clone();
        if spec.is_empty() {
            self.kn_sources.clear();
            self.kn_snapshots.clear();
            self.kn_pending.clear();
            self.kn_detail = None;
            return;
        }
        cx.spawn(async move |this, cx| {
            let sources = client
                .call("knowledge/source/list", json!({ "specId": spec }))
                .await;
            let snapshots = client
                .call("knowledge/snapshot/list", json!({ "specId": spec }))
                .await;
            let pending = client
                .call("knowledge/pending/list", json!({ "specId": spec }))
                .await;
            let list = snapshots
                .as_ref()
                .ok()
                .and_then(|v| v.get("snapshots"))
                .and_then(|v| v.as_array())
                .cloned()
                .unwrap_or_default();
            let chosen = current
                .filter(|id| list.iter().any(|s| s["id"].as_str() == Some(id.as_str())))
                .or_else(|| {
                    list.iter()
                        .find(|s| s["status"].as_str() == Some("locked"))
                        .or_else(|| list.first())
                        .and_then(|s| s["id"].as_str())
                        .map(str::to_string)
                });
            let detail = match &chosen {
                Some(id) => client
                    .call("knowledge/snapshot/get", json!({ "snapshotId": id }))
                    .await
                    .ok(),
                None => None,
            };
            this.update(cx, |this, cx| {
                if this.reader.detail != ticket || this.kn_selected_spec != spec {
                    return;
                }
                cx.notify();
                if let Ok(v) = &sources {
                    this.kn_sources = v["sources"].as_array().cloned().unwrap_or_default();
                }
                if let Ok(v) = &pending {
                    this.kn_pending = v["items"].as_array().cloned().unwrap_or_default();
                }
                this.kn_snapshots = list;
                this.kn_selected_snapshot = chosen;
                this.kn_detail = detail;
            })
            .ok();
        })
        .detach();
    }

    /// 知识页「新建需求」：knowledge/spec/create 后刷新列表并选中新需求。
    pub(crate) fn create_spec(&mut self, cx: &mut Context<Self>) {
        let name = self.kn_new_spec_name.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.status = "请填写需求名称".to_string();
            cx.notify();
            return;
        }
        let client = self.client.clone();
        let project_id = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "knowledge/spec/create",
                    json!({ "projectId": project_id, "name": name }),
                )
                .await;
            this.update(cx, |this, cx| {
                if this.active_project != project_id {
                    return;
                }
                match r {
                    Ok(v) => {
                        let id = v["spec"]["id"].as_str().unwrap_or("").to_string();
                        let label = v["spec"]["name"].as_str().unwrap_or("").to_string();
                        this.kn_new_spec_open = false;
                        this.status = format!("已新建需求 {label}");
                        this.load_kn_spec_list(cx);
                        if !id.is_empty() {
                            this.select_kn_spec(id, cx);
                        } else {
                            cx.notify();
                        }
                    }
                    Err(e) => {
                        this.status = format!("新建需求失败：{e}");
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn select_kn_spec(&mut self, spec_id: String, cx: &mut Context<Self>) {
        if self.kn_selected_spec == spec_id {
            return;
        }
        self.reader.selection += 1;
        self.reader.expanded.clear();
        self.kn_sources.clear();
        self.kn_snapshots.clear();
        self.kn_selected_spec = spec_id;
        self.kn_selected_snapshot = None;
        self.kn_detail = None;
        self.kn_pending.clear();
        self.kn_focus_card = None;
        self.kn_edit_source = None;
        self.load_kn_spec(cx);
        if self.on_chain() {
            self.load_ind_chain(cx);
        }
    }

    pub(crate) fn select_kn_tab(&mut self, tab: String, cx: &mut Context<Self>) {
        if self.kn_tab == tab {
            return;
        }
        self.kn_tab = tab.clone();
        if tab == "spec" {
            self.load_kn_spec_list(cx);
        }
        cx.notify();
    }

    pub(crate) fn load_kn_spec_list(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let project = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let params = if project.is_empty() {
                json!({})
            } else {
                json!({ "projectId": project })
            };
            let r = client.call("knowledge/spec/list", params).await;
            this.update(cx, |this, cx| {
                if this.active_project != project {
                    return;
                }
                if let Ok(v) = r {
                    this.kn_spec_list = v["specs"].as_array().cloned().unwrap_or_default();
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
