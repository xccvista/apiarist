//! 动作方法：project（第 1/1 片）。

use serde_json::json;

use crate::ui::*;
use crate::*;

impl ApiaristView {
    pub(crate) fn refresh_projects(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client.call("project/list", json!({})).await;
            this.update(cx, |this, cx| {
                if let Ok(v) = r {
                    this.projects = parse_projects(&v);
                    if let Some(id) = v.get("activeProjectId").and_then(|v| v.as_str()) {
                        this.active_project = id.to_string();
                    }
                    this.refresh_orchestration(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn select_project(&mut self, project_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("project/select", json!({ "projectId": project_id }))
                .await;
            this.update(cx, |this, cx| {
                if r.is_ok() {
                    this.active_project = project_id;
                    // B4：跨项目的选择态一律清掉，否则会拿 A 项目的资产 id
                    // 去 B 项目里做批量操作（超集校验会过，操作到错误对象）。
                    this.asset_selected.clear();
                    this.asset_detail = None;
                    this.selected = None;
                    this.messages.clear();
                    this.orch_selected_scope = None;
                    this.refresh_all_areas(cx);
                } else if let Err(e) = r {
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
            .ok();
        })
        .detach();
    }
}
