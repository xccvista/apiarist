//! 设置页「Agent 角色配置」动作：列表、新建 / 复制 / 编辑、启停、回读与未保存确认。

use apiarist_core::logging::LogErr;
use serde_json::{json, Value};

use crate::ui::*;

fn role_str(row: &Value, key: &str) -> String {
    row.get(key)
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string()
}

fn upsert_role(roles: &mut Vec<Value>, role: Value) {
    let id = role_str(&role, "id");
    if id.is_empty() {
        return;
    }
    if let Some(slot) = roles
        .iter_mut()
        .find(|r| r.get("id").and_then(Value::as_str) == Some(id.as_str()))
    {
        *slot = role;
    } else {
        roles.push(role);
    }
}

/// 从内核并发冲突文案「角色已被修改（当前修订 N，请回读后重试）」解析当前修订。
fn parse_conflict_revision(msg: &str) -> Option<i64> {
    if !msg.contains("已被修改") && !msg.contains("回读") {
        return None;
    }
    let tail = msg.split("当前修订 ").nth(1)?;
    let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
    Some(digits.parse::<i64>().unwrap_or(0))
}

mod write;

impl ApiaristView {
    /// 读取当前项目角色目录；旧项目 / 过期代号的回包直接丢弃。
    pub(crate) fn refresh_roles(&mut self, cx: &mut Context<Self>) {
        let project_id = self.active_project.clone();
        let panel = &mut self.settings.roles;
        panel.request_seq = panel.request_seq.wrapping_add(1);
        let ticket = panel.request_seq;
        if project_id.is_empty() {
            panel.project_id.clear();
            panel.roles.clear();
            panel.loaded = true;
            cx.notify();
            return;
        }
        if panel.project_id != project_id {
            panel.roles.clear();
            panel.editor = None;
            panel.preview_open = None;
            panel.confirm_discard = false;
            panel.pending_open = None;
            panel.loaded = false;
        }
        panel.project_id = project_id.clone();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "orchestration/roles/list",
                    json!({ "projectId": project_id.clone() }),
                )
                .await;
            this.update(cx, |this, cx| {
                if this.settings.roles.request_seq != ticket || this.active_project != project_id {
                    return;
                }
                match r {
                    Ok(v) => {
                        if v.is_null() {
                            this.settings.roles.roles.clear();
                            this.settings.roles.loaded = true;
                        } else if v.get("projectId").and_then(Value::as_str)
                            == Some(project_id.as_str())
                        {
                            this.settings.roles.roles = v
                                .get("roles")
                                .and_then(Value::as_array)
                                .cloned()
                                .unwrap_or_default();
                            this.settings.roles.loaded = true;
                        }
                    }
                    Err(e) => {
                        this.status = format!("读取角色失败：{e}");
                    }
                }
                cx.notify();
            })
            .ignore_with_log("角色列表回包到达时窗口已关闭");
        })
        .detach();
    }

    fn role_editor_values(&self, cx: &mut Context<Self>) -> (String, String, String) {
        let panel = &self.settings.roles;
        (
            panel.name_input.read(cx).value().to_string(),
            panel.model_input.read(cx).value().to_string(),
            panel.prompt_input.read(cx).value().to_string(),
        )
    }

    pub(crate) fn role_editor_dirty(&self, cx: &mut Context<Self>) -> bool {
        let Some(ed) = &self.settings.roles.editor else {
            return false;
        };
        self.role_editor_values(cx) != ed.baseline
    }

    fn close_role_editor(&mut self) {
        self.settings.roles.editor = None;
        self.settings.roles.confirm_discard = false;
        self.settings.roles.pending_open = None;
        self.settings.roles.pending_project = None;
        self.settings.roles.inputs_stale = false;
    }

    pub(crate) fn role_open_create(&mut self, cx: &mut Context<Self>) {
        self.role_request_open(RoleOpenIntent::Create, cx);
    }

    pub(crate) fn role_open_edit(&mut self, role_id: String, cx: &mut Context<Self>) {
        self.role_request_open(RoleOpenIntent::Edit(role_id), cx);
    }

    pub(crate) fn role_open_copy(&mut self, role_id: String, cx: &mut Context<Self>) {
        self.role_request_open(RoleOpenIntent::Copy(role_id), cx);
    }

    fn role_request_open(&mut self, intent: RoleOpenIntent, cx: &mut Context<Self>) {
        if self.settings.roles.editor.is_some() && self.role_editor_dirty(cx) {
            self.settings.roles.pending_open = Some(intent);
            self.settings.roles.pending_project = None;
            self.settings.roles.confirm_discard = true;
            cx.notify();
            return;
        }
        self.role_open_now(intent, cx);
    }

    /// 未保存草稿时拦截项目切换：显示确认条并记下待切项目；返回 true 表示已拦截。
    pub(crate) fn role_guard_project_switch(
        &mut self,
        project_id: String,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.settings.roles.editor.is_none() || !self.role_editor_dirty(cx) {
            return false;
        }
        self.settings.roles.confirm_discard = true;
        self.settings.roles.pending_open = None;
        self.settings.roles.pending_project = Some(project_id);
        cx.notify();
        true
    }

    fn role_open_now(&mut self, intent: RoleOpenIntent, cx: &mut Context<Self>) {
        let row = match &intent {
            RoleOpenIntent::Create => None,
            RoleOpenIntent::Edit(id) | RoleOpenIntent::Copy(id) => self
                .settings
                .roles
                .roles
                .iter()
                .find(|r| r.get("id").and_then(Value::as_str) == Some(id.as_str()))
                .cloned(),
        };
        if !matches!(intent, RoleOpenIntent::Create) && row.is_none() {
            self.status = "角色不存在，请刷新角色列表".into();
            cx.notify();
            return;
        }
        let panel = &mut self.settings.roles;
        panel.confirm_discard = false;
        panel.pending_open = None;
        panel.pending_project = None;
        panel.editor = Some(match (intent, row) {
            (RoleOpenIntent::Create, _) => RoleEditor::new(
                None,
                None,
                None,
                (String::new(), String::new(), String::new()),
            ),
            (RoleOpenIntent::Edit(id), Some(row)) => {
                let revision = row.get("revision").and_then(Value::as_i64).unwrap_or(0);
                RoleEditor::new(
                    Some(id),
                    None,
                    Some(revision),
                    (
                        role_str(&row, "name"),
                        role_str(&row, "model"),
                        role_str(&row, "prompt"),
                    ),
                )
            }
            (RoleOpenIntent::Copy(id), Some(row)) => {
                let name = format!("{} 副本", role_str(&row, "name"));
                RoleEditor::new(
                    None,
                    Some(id),
                    None,
                    (name, role_str(&row, "model"), role_str(&row, "prompt")),
                )
            }
            _ => return,
        });
        panel.inputs_stale = true;
        cx.notify();
    }

    pub(crate) fn role_toggle_preview(&mut self, role_id: String, cx: &mut Context<Self>) {
        let open = self.settings.roles.preview_open.as_deref() == Some(role_id.as_str());
        self.settings.roles.preview_open = if open { None } else { Some(role_id) };
        cx.notify();
    }

    pub(crate) fn role_editor_cancel(&mut self, cx: &mut Context<Self>) {
        if self.settings.roles.editor.is_none() {
            return;
        }
        if self.role_editor_dirty(cx) {
            self.settings.roles.confirm_discard = true;
            self.settings.roles.pending_open = None;
            self.settings.roles.pending_project = None;
        } else {
            self.close_role_editor();
        }
        cx.notify();
    }

    pub(crate) fn role_confirm_keep(&mut self, cx: &mut Context<Self>) {
        self.settings.roles.confirm_discard = false;
        self.settings.roles.pending_open = None;
        self.settings.roles.pending_project = None;
        cx.notify();
    }

    pub(crate) fn role_confirm_discard(&mut self, cx: &mut Context<Self>) {
        let pending = self.settings.roles.pending_open.take();
        let project = self.settings.roles.pending_project.take();
        self.settings.roles.confirm_discard = false;
        match (pending, project) {
            (Some(intent), _) => self.role_open_now(intent, cx),
            (None, Some(pid)) => {
                self.close_role_editor();
                self.select_project(pid, cx);
            }
            _ => {
                self.close_role_editor();
                cx.notify();
            }
        }
    }
}
