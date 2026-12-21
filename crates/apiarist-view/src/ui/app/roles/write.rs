//! 角色配置的写动作：保存（新建/编辑/复制）、并发冲突回读与启停。

use apiarist_core::logging::LogErr;
use serde_json::{json, Value};

use crate::ui::*;

use super::{parse_conflict_revision, role_str, upsert_role};

impl ApiaristView {
    /// 保存编辑器：新建 / 编辑（带 expectedRevision）/ 复制分别调用对应 RPC。
    pub(crate) fn role_save(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.settings.roles.editor.clone() else {
            return;
        };
        if editor.saving {
            return;
        }
        let (name, model, prompt) = self.role_editor_values(cx);
        let name = name.trim().to_string();
        let model = model.trim().to_string();
        let prompt = prompt.trim().to_string();
        let project_id = if self.settings.roles.project_id.is_empty() {
            self.active_project.clone()
        } else {
            self.settings.roles.project_id.clone()
        };
        let (method, params, label) = if let Some(src) = editor.copy_from.clone() {
            (
                "orchestration/roles/copy",
                json!({ "projectId": project_id, "roleId": src, "name": name }),
                "已复制角色",
            )
        } else if let Some(id) = editor.role_id.clone() {
            let expected_revision = editor.expected_revision.unwrap_or(0);
            (
                "orchestration/roles/update",
                json!({
                    "projectId": project_id,
                    "roleId": id,
                    "name": name,
                    "model": model,
                    "prompt": prompt,
                    "expectedRevision": expected_revision,
                }),
                "已保存角色",
            )
        } else {
            (
                "orchestration/roles/create",
                json!({
                    "projectId": project_id,
                    "name": name,
                    "model": model,
                    "prompt": prompt,
                }),
                "已创建角色",
            )
        };
        if let Some(ed) = self.settings.roles.editor.as_mut() {
            ed.saving = true;
            ed.error = None;
            ed.conflict_revision = None;
        }
        cx.notify();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client.call(method, params).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        let role = v.get("role").cloned().unwrap_or(Value::Null);
                        upsert_role(&mut this.settings.roles.roles, role);
                        this.close_role_editor();
                        this.status = format!("{label}（已写审计）");
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        let conflict = parse_conflict_revision(&msg);
                        if let Some(ed) = this.settings.roles.editor.as_mut() {
                            ed.saving = false;
                            ed.conflict_revision = conflict;
                            ed.error = Some(msg.clone());
                        }
                        this.status = format!("保存角色失败：{msg}");
                    }
                }
                cx.notify();
            })
            .ignore_with_log("角色保存回包到达时窗口已关闭");
        })
        .detach();
    }

    /// 并发冲突后回读最新角色：覆盖表单与修订号，不自动丢弃草稿（由用户点击触发）。
    pub(crate) fn role_reload_conflict(&mut self, cx: &mut Context<Self>) {
        let Some(editor) = self.settings.roles.editor.clone() else {
            return;
        };
        let Some(role_id) = editor.role_id.clone() else {
            return;
        };
        let project_id = if self.settings.roles.project_id.is_empty() {
            self.active_project.clone()
        } else {
            self.settings.roles.project_id.clone()
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "orchestration/roles/list",
                    json!({ "projectId": project_id.clone() }),
                )
                .await;
            this.update(cx, |this, cx| {
                if this.settings.roles.project_id != project_id {
                    return;
                }
                match r {
                    Ok(v) => {
                        if v.get("projectId").and_then(Value::as_str) == Some(project_id.as_str()) {
                            this.settings.roles.roles = v
                                .get("roles")
                                .and_then(Value::as_array)
                                .cloned()
                                .unwrap_or_default();
                        }
                        let row = this
                            .settings
                            .roles
                            .roles
                            .iter()
                            .find(|r| r.get("id").and_then(Value::as_str) == Some(role_id.as_str()))
                            .cloned();
                        let mut reloaded = false;
                        if let (Some(row), Some(ed)) = (row, this.settings.roles.editor.as_mut()) {
                            ed.expected_revision =
                                Some(row.get("revision").and_then(Value::as_i64).unwrap_or(0));
                            ed.baseline = (
                                role_str(&row, "name"),
                                role_str(&row, "model"),
                                role_str(&row, "prompt"),
                            );
                            ed.error = None;
                            ed.conflict_revision = None;
                            ed.saving = false;
                            reloaded = true;
                        }
                        if reloaded {
                            this.settings.roles.inputs_stale = true;
                            this.status = "已回读最新角色".into();
                        } else {
                            this.status = "角色不存在，请重新加载角色列表".into();
                        }
                    }
                    Err(e) => {
                        this.status = format!("回读角色失败：{e}");
                    }
                }
                cx.notify();
            })
            .ignore_with_log("角色回读回包到达时窗口已关闭");
        })
        .detach();
    }

    /// 停用 / 启用角色：成功以回包角色更新行；失败不改本地行。
    pub(crate) fn role_toggle_enabled(
        &mut self,
        role_id: String,
        enable: bool,
        cx: &mut Context<Self>,
    ) {
        let project_id = if self.settings.roles.project_id.is_empty() {
            self.active_project.clone()
        } else {
            self.settings.roles.project_id.clone()
        };
        if project_id.is_empty() {
            return;
        }
        let method = if enable {
            "orchestration/roles/enable"
        } else {
            "orchestration/roles/disable"
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    method,
                    json!({ "projectId": project_id.clone(), "roleId": role_id }),
                )
                .await;
            this.update(cx, |this, cx| {
                if this.settings.roles.project_id != project_id {
                    return;
                }
                match r {
                    Ok(v) => {
                        let role = v.get("role").cloned().unwrap_or(Value::Null);
                        upsert_role(&mut this.settings.roles.roles, role);
                        this.status = if enable {
                            "已启用角色".into()
                        } else {
                            "已停用角色".into()
                        };
                    }
                    Err(e) => {
                        this.status = format!(
                            "{}失败：{e}",
                            if enable {
                                "启用角色"
                            } else {
                                "停用角色"
                            }
                        );
                    }
                }
                cx.notify();
            })
            .ignore_with_log("角色启停回包到达时窗口已关闭");
        })
        .detach();
    }
}
