//! 行业与项目/会话的绑定（bind/unbind、draft_patch、按行业创建或升级会话）。

use serde_json::{json, Value};

use crate::ui::*;
use apiarist_core::logging::LogErr;

impl ApiaristView {
    /// 字段级编辑：把 JSON Pointer 的值写入选中包的草稿。
    pub(crate) fn ind_patch_field(&mut self, pack_id: String, cx: &mut Context<Self>) {
        let pointer = self.ind_field_pointer.read(cx).value().to_string();
        let raw = self.ind_field_value.read(cx).value().to_string();
        let value: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => {
                self.status = format!("值不是合法 JSON：{e}");
                cx.notify();
                return;
            }
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "industry/draft_patch",
                    json!({ "packId": pack_id, "pointer": pointer, "value": value }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    this.status = format!(
                        "字段已写入草稿 rev {} · 变更 {} 项",
                        v["draft"]["rev"].as_i64().unwrap_or(0),
                        v["draft"]["changes"]["changedCount"].as_i64().unwrap_or(0),
                    );
                    this.refresh_industry(cx);
                }
                Err(e) => {
                    this.status = format!("字段编辑失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 行业包动作：publish / discard / delete / restore。
    pub(crate) fn ind_action(
        &mut self,
        pack_id: String,
        action: &'static str,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(&format!("industry/{action}"), json!({ "packId": pack_id }))
                .await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.status = format!("行业包操作完成：{action}");
                    this.refresh_industry(cx);
                }
                Err(e) => {
                    this.status = format!("行业包操作失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn ind_bind(&mut self, pack_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let project = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "industry/bind",
                    json!({ "packId": pack_id, "projectId": project }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.status = "项目已绑定行业包".into();
                    this.refresh_industry(cx);
                }
                Err(e) => {
                    this.status = format!("绑定失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn ind_unbind(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let project = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("industry/unbind", json!({ "projectId": project }))
                .await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.status = "项目已解绑行业包".into();
                    this.refresh_industry(cx);
                }
                Err(e) => {
                    this.status = format!("解绑失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // -- 收件箱与审计（需求 §11） -------------------------------------------

    /// 用户显式触发：把会话固定修订升到项目行业包的最新正式修订。
    pub(crate) fn upgrade_session_industry(&mut self, session_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "session/upgrade_industry",
                    json!({ "sessionId": session_id }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    let rev = v.get("rev").and_then(|x| x.as_i64()).unwrap_or(0);
                    let changed = v.get("changed").and_then(|x| x.as_bool()).unwrap_or(false);
                    this.status = if changed {
                        format!("会话行业修订已升级到 rev {rev}")
                    } else {
                        format!("会话已是行业包最新修订 rev {rev}")
                    };
                    this.refresh_sessions(false, cx);
                }
                Err(e) => {
                    this.status = format!("升级行业修订失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 当前项目继承的行业包名（新建会话弹窗里只读展示；包由项目绑定，不在会话上选）。
    pub(crate) fn new_session_industry_groups(&self, project_id: &str) -> Vec<(String, String)> {
        let project = self.projects.iter().find(|p| p.id == project_id);
        let bound = project.and_then(|p| p.industry.clone());
        match bound {
            Some(name) => vec![(name.clone(), name)],
            None => vec![("未绑定行业包".to_string(), "未绑定行业包".to_string())],
        }
    }

    /// 新建会话（C1）：名称 / 项目 / 工作目录都由调用方给出，直接落到 `session/new`。
    ///
    /// 工作目录留空时**不传**该字段，让内核自己分配 `data_dir/workspaces/<id>`
    /// ——前端拼这个路径会把「自动分配」的规则复制一份，改内核就漂了。
    pub(crate) fn create_session_with_industry(
        &mut self,
        name: String,
        project_id: String,
        working_dir: String,
        provider_ref: Option<String>,
        cx: &mut Context<Self>,
    ) {
        // F2：占位「未绑定行业包」不得嵌进确认句——未绑定时整句换文案。
        let label = self
            .new_session_industry_groups(&project_id)
            .first()
            .map(|(_, name)| name.clone())
            .filter(|name| name != "未绑定行业包");
        let mut params = json!({ "name": name });
        if !project_id.is_empty() {
            params["projectId"] = json!(project_id.clone());
        }
        if let Some(ep) = provider_ref.filter(|e| !e.trim().is_empty()) {
            params["providerRef"] = json!(ep);
        }
        let dir = working_dir.trim().to_string();
        if !dir.is_empty() {
            params["workingDir"] = json!(dir);
        }
        let client = self.client.clone();
        let origin = self.active_project.clone();
        let project_ticket = self.reader.project_request;
        cx.spawn(async move |this, cx| {
            let r = client.call("session/new", params).await;
            this.update(cx, |this, cx| {
                if project_ticket != this.reader.project_request || this.active_project != origin {
                    return;
                }
                match r {
                    Ok(v) => {
                        if !project_id.is_empty() && this.active_project != project_id {
                            this.enter_project(project_id, cx);
                        }
                        if let Some(id) = v.get("sessionId").and_then(|v| v.as_str()) {
                            // 切到新会话前收好上一个会话正在生成的预览（#124）。
                            this.stash_active_stream();
                            this.sess_list.awaiting_selection = false;
                            this.selected = Some(id.to_string());
                            this.messages.clear();
                            this.streaming = None;
                            this.streaming_reasoning = None;
                            this.gen_start = None;
                            this.modal = None;
                            this.touch_tab(id);
                        }
                        this.status = match &label {
                            Some(name) => format!("将使用行业包 {name} 的当前修订 · 已新建会话"),
                            None => "当前项目未绑定行业包 · 已新建会话".to_string(),
                        };
                        this.refresh_sessions(false, cx);
                    }
                    Err(e) => this.status = format!("新建会话失败：{e}"),
                }
                cx.notify();
            })
            .ignore_with_log("项目数据返回时窗口已关闭");
        })
        .detach();
    }
}
