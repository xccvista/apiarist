//! 动作方法：project（第 1/1 片）。

use apiarist_core::logging::LogErr;
use serde_json::json;

use crate::ui::*;
use crate::*;

impl ApiaristView {
    /// 各页共用项目切换失效路径，避免晚到的后台列表复用上个项目的来源。
    pub(super) fn apply_project_list(&mut self, v: &serde_json::Value, cx: &mut Context<Self>) {
        self.projects = parse_projects(v);
        if let Some(id) = v["activeProjectId"].as_str().filter(|id| !id.is_empty()) {
            if self.active_project != id {
                let changed = !self.active_project.is_empty();
                self.enter_project(id.to_owned(), cx);
                if changed {
                    self.refresh_sessions(false, cx);
                }
                if self.view == shell::View::Knowledge || self.on_chain() {
                    self.refresh_knowledge(cx);
                }
            }
        }
    }
    pub(crate) fn refresh_projects(&mut self, cx: &mut Context<Self>) {
        self.load_projects(self.active_project.is_empty(), cx);
    }

    pub(super) fn load_projects(&mut self, initial: bool, cx: &mut Context<Self>) {
        let ticket = self.reader.project_request;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client.call("project/list", json!({})).await;
            this.update(cx, |this, cx| {
                if ticket != this.reader.project_request {
                    return;
                }
                if let Ok(v) = r {
                    if v["activeProjectId"]
                        .as_str()
                        .is_some_and(|id| !id.is_empty())
                    {
                        let changed = !this.active_project.is_empty()
                            && v["activeProjectId"] != this.active_project;
                        this.apply_project_list(&v, cx);
                        if initial && !changed {
                            this.refresh_sessions(true, cx);
                        }
                        this.refresh_orchestration(cx);
                        return;
                    }
                }
                this.status = "无法确认活动项目，请刷新项目列表".into();
                cx.notify();
            })
            .ignore_with_log("项目列表返回时窗口已关闭");
        })
        .detach();
    }

    /// 切换成功就撤下旧项目内容，不能等新列表成功后才隐藏。
    pub(super) fn enter_project(&mut self, id: String, cx: &mut Context<Self>) {
        self.clear_knowledge();
        if !self.active_project.is_empty() && self.active_project != id {
            self.preview.flow.reset();
            self.preview.pending.reset();
            self.reader.project_request += 1;
            if !self.sess_list.sync_draft
                && (!self.input_state.read(cx).value().is_empty()
                    || self
                        .selected
                        .as_ref()
                        .is_some_and(|id| self.drafts.contains_key(id)))
            {
                self.stash_current_draft(cx);
            }
            self.stash_active_stream();
            self.sess_list.request += 1;
            self.sess_list.sync_draft = true;
            self.sess_list.awaiting_selection = true;
            self.message_load += 1;
            self.sessions.clear();
            self.tabs.clear();
            self.selected = None;
            self.messages.clear();
            self.working_dir.clear();
            self.busy = false;
            self.gen_start = None;
            self.inspector = Default::default();
            self.changes.clear();
            self.changes_detail = None;
            self.changes_cursor = None;
            self.changes_selected = None;
            self.change_dirs.clear();
            self.inbox_pending = 0;
            self.inbox_items.clear();
            self.assets.clear();
            self.asset_stats = Default::default();
            self.asset_session.clear();
            self.asset_page = 0;
            self.asset_edit_id = None;
            self.asset_register_open = false;
            // 切项目丢弃上一项目未完成的关闭确认；页面集按项目隔离保留。
            self.pages.close_confirm = None;
            self.asset_selected.clear();
            self.asset_detail = None;
            self.orch_selected_scope = None;
            self.orch_scope_delete = None;
            self.orch_edit_sched_id = None;
            self.orch_reset_confirm = false;
            self.orch_summary.clear();
            self.orch_scopes.clear();
            self.orch_tasks.clear();
            self.orch_events.clear();
            self.orch_event_log.clear();
            self.orch_schedules.clear();
            self.stage_strip = Default::default();
            self.settings.roles.reset();
        }
        self.active_project = id;
        if self.view == shell::View::Settings {
            self.refresh_roles(cx);
        }
        cx.notify();
    }

    pub(crate) fn select_project(&mut self, project_id: String, cx: &mut Context<Self>) {
        if self.role_guard_project_switch(project_id.clone(), cx) {
            return;
        }
        self.preview.flow.reset();
        self.preview.pending.reset();
        self.reader.project_request += 1;
        let ticket = self.reader.project_request;
        self.clear_knowledge();
        cx.notify();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("project/select", json!({ "projectId": project_id }))
                .await;
            this.update(cx, |this, cx| {
                if ticket != this.reader.project_request {
                    return;
                }
                if r.is_ok() {
                    this.enter_project(project_id, cx);
                    this.refresh_all_areas(cx);
                } else if let Err(e) = r {
                    if this.view == shell::View::Knowledge || this.on_chain() {
                        this.refresh_knowledge(cx);
                    }
                    this.status = format!("切换项目失败：{e}");
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 打开重命名：把当前名称灌进输入框。
    pub(crate) fn start_rename_project(
        &mut self,
        project_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = self
            .projects
            .iter()
            .find(|p| p.id == project_id)
            .map(|p| p.name.clone())
            .unwrap_or_default();
        self.ind_rename_id = Some(project_id);
        let state = self.ind_rename_name.clone();
        cx.update_entity(&state, |st, st_cx| st.set_value(name, window, st_cx));
        cx.notify();
    }

    /// 取消重命名。
    pub(crate) fn cancel_rename_project(&mut self, cx: &mut Context<Self>) {
        self.ind_rename_id = None;
        cx.notify();
    }

    /// 行业页「重命名项目」：project/rename。
    pub(crate) fn rename_project(&mut self, project_id: String, cx: &mut Context<Self>) {
        let name = self.ind_rename_name.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.status = "请填写新的项目名称".to_string();
            cx.notify();
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "project/rename",
                    json!({ "projectId": project_id, "name": name }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.ind_rename_id = None;
                    this.status = "项目已重命名".to_string();
                    this.refresh_projects(cx);
                }
                Err(e) => {
                    this.status = format!("重命名失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 行业页「归档项目」：内核只登记待批，不直接归档（破坏性动作走收件箱）。
    pub(crate) fn request_archive_project(&mut self, project_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("project/archive", json!({ "projectId": project_id }))
                .await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.status = "已登记项目归档申请，请在收件箱批准后生效".to_string();
                    this.refresh_inbox_pending(cx);
                }
                Err(e) => {
                    this.status = format!("归档申请失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 新建项目实例：目录唯一 + 绑定当前行业包。
    pub(crate) fn create_project_instance(&mut self, pack_id: String, cx: &mut Context<Self>) {
        let name = self.ind_project_name.read(cx).value().trim().to_string();
        let root_dir = self.ind_project_dir.read(cx).value().trim().to_string();
        if name.is_empty() {
            self.status = "项目名称不能为空".into();
            cx.notify();
            return;
        }
        if root_dir.is_empty() {
            self.status = "工作目录不能为空".into();
            cx.notify();
            return;
        }
        if pack_id.is_empty() {
            self.status = "当前项目未绑定行业包，请先绑定".into();
            cx.notify();
            return;
        }
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "project/create",
                    json!({ "name": name, "rootDir": root_dir, "packId": pack_id }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    let pid = v["project"]["id"].as_str().unwrap_or("").to_string();
                    if let Some(warn) = v["warn"].as_str().filter(|w| !w.is_empty()) {
                        this.status = "项目已登记，目录初始化失败，请勿重复登记".into();
                        this.notice = Some(format!("项目已登记，目录初始化失败：{warn}"));
                        this.refresh_projects(cx);
                        cx.notify();
                        return;
                    }
                    this.status = "已新建项目实例".into();
                    if pid.is_empty() {
                        this.refresh_industry(cx);
                    } else {
                        this.select_project(pid, cx);
                    }
                }
                Err(e) => {
                    this.status = format!("新建项目失败：{e}");
                    cx.notify();
                }
            })
            .ignore_with_log("项目登记返回时窗口已关闭");
        })
        .detach();
    }
}
