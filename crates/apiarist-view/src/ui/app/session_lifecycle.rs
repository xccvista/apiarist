//! 会话生命周期（list/create/close/reopen）与进度加载。
//! 结束会话的确认弹窗与 `session/close` 提交见 [`super::end_session`]。

use apiarist_core::logging::LogErr;
use serde_json::{json, Value};

use crate::ui::*;

impl ApiaristView {
    pub(crate) fn refresh_sessions(&mut self, auto_create: bool, cx: &mut Context<Self>) {
        let project_id = self.active_project.clone();
        if project_id.is_empty() {
            return;
        }
        self.sess_list.request += 1;
        let ticket = self.sess_list.request;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let params = json!({ "projectId": project_id });
            let r = client.call("session/list", params).await;
            this.update(cx, |this, cx| {
                if this.sess_list.request != ticket || this.active_project != project_id {
                    return;
                }
                if let Ok(v) = r {
                    this.sessions = parse_sessions(&v);
                    this.sessions
                        .retain(|s| s.project_id.as_ref().is_none_or(|pid| pid == &project_id));
                    let existing: Vec<String> =
                        this.sessions.iter().map(|s| s.id.clone()).collect();
                    if !this.view_state_applied {
                        // 首次拿到内核会话列表：按 R9 恢复 tab 列表 / 激活项。
                        // 已删除或不存在的会话 id 一律剔除（会话是否存在以内核为准）。
                        this.view_state_applied = true;
                        let saved = this.pending_view_state.take().unwrap_or_default();
                        // 折叠态是纯视图偏好，不依赖会话是否存在，恢复时直接采纳。
                        this.overlay.insp_collapsed = saved.inspector_collapsed;
                        this.overlay.sess_col_collapsed = saved.session_list_collapsed;
                        // 排序档同样是纯视图偏好：不认识的值由 `from_key` 回落默认档。
                        this.sess_list.sort = SessionSort::from_key(&saved.session_sort);
                        this.tabs = view_state::prune_tabs(&saved.tabs, &existing);
                        if let Some(id) =
                            view_state::resolve_active(&this.tabs, saved.active.as_deref())
                        {
                            // 只加载活动会话内容；草稿不恢复
                            this.select_session(id, cx);
                        } else if existing.is_empty() {
                            // 上次引用的会话全被删光：把裁剪结果落盘（保留窗口几何），
                            // 别让失效引用一直留在文件里。有会话时下面的自动选中会落盘。
                            this.persist_view_state();
                        }
                    } else {
                        // 后台刷新（新建 / 删除 / 改名）时同步剔除失效 tab
                        let pruned = view_state::prune_tabs(&this.tabs, &existing);
                        if pruned != this.tabs {
                            this.tabs = pruned;
                            this.persist_view_state();
                        }
                    }
                    cx.notify();
                    this.refresh_inbox_pending(cx);
                    // 仅首次加载时「空则自动建一个」；删除后刷新不应又建出新会话。
                    // 有会话但还没选中时自动选最近的。
                    if auto_create && this.sessions.is_empty() && this.selected.is_none() {
                        // 首次加载的空库兜底：静默建一个默认会话，不弹「新建会话」。
                        this.create_session_with_industry(
                            "新会话".to_string(),
                            this.active_project.clone(),
                            String::new(),
                            None,
                            cx,
                        );
                    } else if this.selected.is_none() {
                        if let Some(s) = this.sessions.first() {
                            let id = s.id.clone();
                            this.select_session(id, cx);
                        }
                    }
                } else {
                    this.status = "无法读取当前项目会话，请重试".into();
                    cx.notify();
                }
            })
            .ignore_with_log("会话列表返回时窗口已关闭");
        })
        .detach();
    }

    /// 结束会话：打开冷归档确认弹窗，确认后走 `session/close`（可恢复）。
    ///
    /// 会话页不再提供 `session/delete` 硬删入口；内核端点保留给 CLI 等显式场景。
    pub(crate) fn end_session(&mut self, id: String, cx: &mut Context<Self>) {
        self.open_end_session_modal(id, cx);
    }

    /// 恢复已归档/已结束会话（session/reopen）。
    pub(crate) fn reopen_session(&mut self, id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("session/reopen", json!({ "sessionId": id }))
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(_) => {
                        this.status = "已恢复会话".into();
                        this.refresh_sessions(false, cx);
                    }
                    Err(e) => this.status = format!("恢复会话失败：{e}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn load_session_progress(&mut self, session_id: String, cx: &mut Context<Self>) {
        if session_id.is_empty() {
            self.ind_import_status = "未关联需求".to_string();
            self.overlay.spec_bound.clear();
            cx.notify();
            return;
        }

        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("chain/session_progress", json!({ "sessionId": session_id }))
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        let spec_id = v.get("specId").and_then(Value::as_str).unwrap_or("");
                        let bound = if spec_id.is_empty() || spec_id == "null" {
                            ""
                        } else {
                            spec_id
                        };
                        // Spec 选择器要靠这个 id 标出「当前绑定」，只有文案不够。
                        this.overlay.spec_bound = bound.to_string();
                        if bound.is_empty() {
                            this.ind_import_status = "未关联需求".to_string();
                        } else {
                            let done = v.get("done").and_then(Value::as_i64).unwrap_or(0);
                            let total = v.get("total").and_then(Value::as_i64).unwrap_or(0);
                            this.ind_import_status = format!("Spec 进度 {}/{}", done, total);
                        }
                    }
                    Err(_) => {
                        this.ind_import_status = "未关联需求".to_string();
                        this.overlay.spec_bound.clear();
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 会话是否已结束/归档（树分组与只读判定共用）。
    pub(crate) fn session_is_ended(&self, session_id: &str) -> bool {
        self.sessions
            .iter()
            .find(|s| s.id == session_id)
            .map(|s| matches!(s.status.as_str(), "ended" | "archived"))
            .unwrap_or(false)
    }

    /// 打开「新建会话」弹窗（原先是直接建一个空会话，名称与目录都无法指定）。
    pub(crate) fn create_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name_state = self.ns_name.clone();
        cx.update_entity(&name_state, |st, st_cx| st.set_value("", window, st_cx));
        let dir_state = self.ns_dir.clone();
        cx.update_entity(&dir_state, |st, st_cx| st.set_value("", window, st_cx));
        self.open_new_session_modal(cx);
    }

    /// 提交「新建会话」弹窗。
    pub(crate) fn submit_new_session(&mut self, cx: &mut Context<Self>) {
        let name = self.ns_name.read(cx).value().trim().to_string();
        let dir = self.ns_dir.read(cx).value().trim().to_string();
        let name = if name.is_empty() {
            "新会话".to_string()
        } else {
            name
        };
        let project_id = self
            .overlay
            .ns_project
            .clone()
            .unwrap_or_else(|| self.active_project.clone());
        let provider_ref = self.overlay.ns_endpoint.clone();
        self.create_session_with_industry(name, project_id, dir, provider_ref, cx);
    }

    /// #130 已读上报：把「打开该会话」的时刻写进内核游标，本地徽标同步清零。
    /// 上报失败只让徽标偏多，不该打断会话切换，故按次要失败降级为日志。
    pub(crate) fn mark_session_read(&mut self, id: String, cx: &mut Context<Self>) {
        match self.sessions.iter_mut().find(|s| s.id == id) {
            // 缓存里已是 0 就不要再发一次空 RPC。
            Some(s) if s.unread_count == 0 => return,
            Some(s) => s.unread_count = 0,
            None => {}
        }
        let client = self.client.clone();
        cx.spawn(async move |_, _| {
            client
                .call("session/mark_read", json!({ "sessionId": id }))
                .await
                .ignore_with_log("已读上报失败，未读徽标可能偏多");
        })
        .detach();
    }

    /// 用户点击会话：先落草稿再切换，切换后恢复目标会话草稿（FR-SESS-19）。
    pub(crate) fn activate_session(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selected.as_deref() == Some(id.as_str()) {
            return;
        }
        self.select_session(id.clone(), cx);
        self.restore_draft(&id, window, cx);
    }
}
