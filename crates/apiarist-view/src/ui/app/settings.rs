//! 动作方法：settings（第 1/1 片）。

use std::collections::HashMap;

use gpui_kit::component::input::InputState;
use serde_json::{json, Value};

use crate::permission_panel::{drop_permission, PermissionItem};
use crate::permission_state::rebuild_permissions;
use crate::ui::*;

/// 设置页状态。values / schema / 授权镜像的真值都在内核，这里只是缓存；
/// `inputs` 是数值项的可键入输入框（按 key 懒建，键集随内核 schema 变化）。
pub(crate) struct SettingsPanel {
    pub(crate) values: Value,
    pub(crate) schema: Vec<Value>,
    pub(crate) inputs: HashMap<String, Entity<InputState>>,
    /// 内核回包后要把权威值写回输入框（夹取结果 / 恢复默认 / 别处改值）。
    pub(crate) inputs_stale: bool,
    /// 「授权」区块：内核 permission/list 返回的 grants（字段缺失显示「—」）。
    pub(crate) permission_grants: Vec<Value>,
    /// 是否已触发过 permission/list（避免每帧重复拉取）。
    pub(crate) permissions_loaded: bool,
    /// 「Agent 角色配置」区块状态（V2-14）：角色目录、编辑器与输入控件。
    pub(crate) roles: crate::ui::types::RolesPanel,
}

impl ApiaristView {
    /// 切换当前会话的 authMode（confirm / memory / auto）。
    /// 仅在内核确认后更新本地状态并写 status；失败时不改本地值。
    pub(crate) fn set_auth_mode(&mut self, mode: String, cx: &mut Context<Self>) {
        let Some(session_id) = self.selected.clone() else {
            return;
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "session/auth_mode",
                    json!({ "sessionId": session_id, "mode": mode }),
                )
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        if let Some(am) = v.get("authMode").and_then(|x| x.as_str()) {
                            this.auth_mode = am.to_string();
                        } else {
                            this.auth_mode = mode.clone();
                        }
                        this.status = format!("authMode: {}", this.auth_mode);
                    }
                    Err(e) => {
                        this.status = format!("authMode 切换失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn refresh_settings(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client.call("settings/get", json!({})).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        this.settings.values = v["values"].clone();
                        this.settings.schema = v["schema"].as_array().cloned().unwrap_or_default();
                        this.settings.inputs_stale = true;
                    }
                    Err(e) => this.status = format!("读取设置失败：{e}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn update_setting(&mut self, key: String, value: Value, cx: &mut Context<Self>) {
        let mut patch = serde_json::Map::new();
        patch.insert(key, value);
        self.apply_settings_patch(Value::Object(patch), "设置已保存（即时生效，已写审计）", cx);
    }

    /// 「恢复默认」（#121）：把 schema 登记的默认值一次性提交；空补丁不提交。
    pub(crate) fn restore_settings_defaults(&mut self, cx: &mut Context<Self>) {
        let patch =
            crate::ui::app::settings_defaults::settings_default_patch(&self.settings.schema);
        if patch.is_empty() {
            self.status = "设置项缺少默认值，未恢复".into();
            cx.notify();
            return;
        }
        self.apply_settings_patch(Value::Object(patch), "已恢复默认（即时生效，已写审计）", cx);
    }

    /// 提交一批设置；成功后以内核回执的 `values` 为准刷新本地镜像。
    fn apply_settings_patch(&mut self, patch: Value, ok_msg: &'static str, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("settings/update", json!({ "values": patch }))
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        this.settings.values = v["values"].clone();
                        // 数值框的值只在渲染开头按 `inputs_stale` 同步一次；不置脏，
                        // 点档位/步进改完值，输入框里仍留着改之前的旧数字（内核已改）。
                        this.settings.inputs_stale = true;
                        this.status = ok_msg.into();
                    }
                    Err(e) => this.status = format!("设置未保存：{e}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // -- 编排页（项目选择器 + Scope / Task / 事件） -------------------------

    /// 视图只提交裁定，不参与授权判定；内核的 Broker 把结果投递给等待中的工具。
    pub(crate) fn reply_permission(
        &mut self,
        request_id: String,
        decision: &'static str,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        let params = json!({ "requestId": request_id.clone(), "decision": decision });
        cx.spawn(async move |this, cx| {
            let r = client.call("permission/reply", params).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(_) => {
                        drop_permission(&mut this.permissions, &request_id);
                        // 会话流里那张持久卡也要跟着落终态：视图手上的消息是早先
                        // session/load 进来的，不就地改写就会一直停在「等待确认」。
                        settle_approval_card(
                            &mut this.messages,
                            &request_id,
                            approval_status_of_decision(decision),
                        );
                    }
                    Err(e) => {
                        this.status = format!("授权回复失败：{e}");
                        // 回复失败多半是请求已结束（超时 / 轮次取消 / 别处已裁定），而内核的
                        // Broker 过期时不推 `permission/resolved`，卡片会永久残留（#139）。
                        // 这里不猜错误文案，直接按内核 pending 重建一次。
                        this.refresh_pending_permissions(cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 以内核 pending 为准重建授权卡片（`rebuild_permissions` 先清后写，消失的请求即消失）。
    pub(crate) fn refresh_pending_permissions(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("permission/requests", json!({ "state": "pending" }))
                .await;
            this.update(cx, |this, cx| {
                if let Ok(v) = r {
                    let incoming: Vec<PermissionItem> = v
                        .get("requests")
                        .and_then(|r| r.as_array())
                        .map(|list| list.iter().map(PermissionItem::from_params).collect())
                        .unwrap_or_default();
                    rebuild_permissions(&mut this.permissions, incoming);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // -- 对话 ---------------------------------------------------------------

    /// 把当前 effort/temp 两个档位推送给内核（会话级参数覆盖）。
    pub(crate) fn push_config(&mut self, cx: &mut Context<Self>) {
        let Some(sid) = self.selected.clone() else {
            return;
        };
        let effort = EFFORTS[self.effort_idx].0;
        let temp = TEMPS[self.temp_idx].0;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "set_config_option",
                    json!({
                        "sessionId": sid,
                        "value": {
                            "temperature": temp,
                            "reasoningEffort": effort,
                        }
                    }),
                )
                .await;
            this.update(cx, |this, cx| {
                if let Ok(v) = r {
                    if let Some(note) = v.get("config").and_then(|c| c.as_str()) {
                        this.status = note.to_string();
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 设置页「授权」区块：拉取内核授权清单。
    pub(crate) fn refresh_permissions(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client.call("permission/list", json!({})).await;
            this.update(cx, |this, cx| {
                if let Ok(v) = r {
                    this.settings.permission_grants = v
                        .get("grants")
                        .and_then(|g| g.as_array())
                        .cloned()
                        .unwrap_or_default();
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 撤销一条授权：调用 permission/revoke 后重新拉取并提示撤销数量。
    pub(crate) fn revoke_permission(&mut self, grant_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("permission/revoke", json!({ "grantId": grant_id }))
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        let n = v.get("revoked").and_then(|x| x.as_i64()).unwrap_or(0);
                        this.status = format!("已撤销授权 {n} 项");
                    }
                    Err(e) => this.status = format!("撤销授权失败：{e}"),
                }
                this.refresh_permissions(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
