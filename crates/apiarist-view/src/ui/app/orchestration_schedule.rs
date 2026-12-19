//! 编排调度（schedule 创建/更新/删除/运行/切换与状态刷新）。

use serde_json::{json, Value};

use crate::ui::*;
use apiarist_core::logging::LogErr;

impl ApiaristView {
    /// 编排页「新建定时」：orchestration/schedule/create（cron 合法性由内核校验）。
    pub(crate) fn create_schedule(&mut self, cx: &mut Context<Self>) {
        let name = self.orch_new_sched_name.read(cx).value().trim().to_string();
        let flow = self.orch_new_sched_flow.read(cx).value().trim().to_string();
        let cron = self.orch_new_sched_cron.read(cx).value().trim().to_string();
        let output = self
            .orch_new_sched_output
            .read(cx)
            .value()
            .trim()
            .to_string();
        if name.is_empty() || flow.is_empty() || cron.is_empty() {
            self.status = "名称、flow、cron 都必填".to_string();
            cx.notify();
            return;
        }
        let client = self.client.clone();
        let project_id = self.active_project.clone();
        let pack_id = self
            .projects
            .iter()
            .find(|p| p.id == self.active_project)
            .and_then(|p| p.industry.clone())
            .unwrap_or_default();
        // 唤醒收件人（台账 D9b）：固化当前选中会话；无会话时不传，内核走收件箱兜底。
        let notify_session = self.selected.clone();
        cx.spawn(async move |this, cx| {
            let mut params = json!({
                "projectId": project_id,
                "packId": pack_id,
                "flow": flow,
                "name": name,
                "cron": cron,
            });
            if !output.is_empty() {
                params["output"] = json!(output);
            }
            if let Some(sid) = notify_session {
                params["sessionId"] = json!(sid);
            }
            let r = client.call("orchestration/schedule/create", params).await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.orch_new_sched_open = false;
                    this.status = "已新建定时作业".to_string();
                    this.refresh_orchestration(cx);
                }
                Err(e) => {
                    this.status = format!("新建定时失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 打开定时编辑：把当前行的值灌进输入框。
    pub(crate) fn start_edit_schedule(
        &mut self,
        id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let row = self
            .orch_schedules
            .iter()
            .find(|s| s["id"].as_str() == Some(id.as_str()))
            .cloned();
        let Some(row) = row else {
            self.status = "定时不存在，请刷新".to_string();
            cx.notify();
            return;
        };
        let name = row["name"].as_str().unwrap_or("").to_string();
        let flow = row["flow"].as_str().unwrap_or("").to_string();
        let cron = row["cron"].as_str().unwrap_or("").to_string();
        self.orch_edit_sched_id = Some(id);
        let name_state = self.orch_sched_name.clone();
        cx.update_entity(&name_state, |st, st_cx| st.set_value(name, window, st_cx));
        let flow_state = self.orch_sched_flow.clone();
        cx.update_entity(&flow_state, |st, st_cx| st.set_value(flow, window, st_cx));
        let cron_state = self.orch_sched_cron.clone();
        cx.update_entity(&cron_state, |st, st_cx| st.set_value(cron, window, st_cx));
        cx.notify();
    }

    /// 保存定时编辑：只提交非空字段，其余沿用内核当前值。
    pub(crate) fn save_schedule(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.orch_edit_sched_id.clone() else {
            return;
        };
        let name = self.orch_sched_name.read(cx).value().trim().to_string();
        let flow = self.orch_sched_flow.read(cx).value().trim().to_string();
        let cron = self.orch_sched_cron.read(cx).value().trim().to_string();
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let mut params = json!({ "scheduleId": id });
            if !name.is_empty() {
                params["name"] = json!(name);
            }
            if !flow.is_empty() {
                params["flow"] = json!(flow);
            }
            if !cron.is_empty() {
                params["cron"] = json!(cron);
            }
            let r = client.call("orchestration/schedule/update", params).await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.orch_edit_sched_id = None;
                    this.status = "定时已更新".to_string();
                    this.refresh_orchestration(cx);
                }
                Err(e) => {
                    this.status = format!("更新定时失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 取消定时编辑。
    pub(crate) fn cancel_edit_schedule(&mut self, cx: &mut Context<Self>) {
        self.orch_edit_sched_id = None;
        cx.notify();
    }

    /// 定时动作：enable / disable / delete / run。
    pub(crate) fn schedule_action(
        &mut self,
        id: String,
        action: &'static str,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = match action {
                "enable" | "disable" => {
                    client
                        .call(
                            "orchestration/schedule/toggle",
                            json!({ "scheduleId": id, "enabled": action == "enable" }),
                        )
                        .await
                }
                "delete" => {
                    client
                        .call("orchestration/schedule/delete", json!({ "scheduleId": id }))
                        .await
                }
                "run" => {
                    client
                        .call("orchestration/schedule/run", json!({ "scheduleId": id }))
                        .await
                }
                _ => return,
            };
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    if v["pending"].as_bool().unwrap_or(false) {
                        let label = if action == "delete" {
                            "删除"
                        } else {
                            "停用"
                        };
                        this.status = format!(
                            "已登记{label}申请 {}，请在收件箱批准",
                            v["item"]["id"].as_str().unwrap_or("")
                        );
                        this.refresh_inbox(cx);
                    } else {
                        this.status = format!("定时已处理：{action}");
                    }
                    this.refresh_orchestration(cx);
                }
                Err(e) => {
                    this.status = format!("定时操作失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn refresh_orchestration(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let project = self.active_project.clone();
        let project_ticket = self.reader.project_request;
        cx.spawn(async move |this, cx| {
            let stage_client = client.clone();
            let stage_project = project.clone();
            let stage_r = stage_client
                .call("industry/stage", json!({ "projectId": stage_project }))
                .await;
            this.update(cx, |this, cx| {
                if project_ticket != this.reader.project_request || this.active_project != project {
                    return;
                }
                if let Ok(v) = stage_r {
                    this.stage_strip = v;
                } else {
                    this.stage_strip = Value::Null;
                }
                cx.notify();
            })
            .ignore_with_log("项目数据返回时窗口已关闭");
            let params = if project.is_empty() {
                json!({})
            } else {
                json!({ "projectId": project })
            };
            let r = client.call("orchestration/status", params.clone()).await;
            let schedules = client
                .call("orchestration/schedule/list", params)
                .await;
            this.update(cx, |this, cx| {
                if project_ticket != this.reader.project_request || this.active_project != project {
                    return;
                }
                if let Ok(v) = &schedules {
                    this.orch_schedules =
                        v["schedules"].as_array().cloned().unwrap_or_default();
                    this.orch_cron_hint = v["cronHint"].as_str().unwrap_or("").to_string();
                }
                if let Ok(v) = r {
                    let p = &v["project"];
                    this.orch_summary = format!(
                        "{} · 未终态编排 {} · 运行 {} · 等授权 {} · 已验证 {}｜调度器 {}（模型调用 {} · 节省推理 {}）",
                        p["name"].as_str().unwrap_or(""),
                        v["openScopes"].as_i64().unwrap_or(0),
                        v["runningTasks"].as_i64().unwrap_or(0),
                        v["awaitingTasks"].as_i64().unwrap_or(0),
                        v["verifiedTasks"].as_i64().unwrap_or(0),
                        v["scheduler"]["state"].as_str().unwrap_or("?"),
                        v["scheduler"]["modelCalls"].as_i64().unwrap_or(0),
                        v["scheduler"]["savedInference"].as_i64().unwrap_or(0),
                    );
                    this.orch_scopes = v["scopes"].as_array().cloned().unwrap_or_default();
                    this.orch_tasks = v["tasks"].as_array().cloned().unwrap_or_default();
                    this.orch_events = v["events"].as_array().cloned().unwrap_or_default();
                    // 筛选档生效时快照不带过滤：日志区读服务端拉取结果，
                    // 这里按当前档重拉一次，避免刷新后日志与筛选档脱节（C7b）。
                    if !this.orch_event_category.is_empty() {
                        this.reload_orch_events(cx);
                    }
                }
            })
            .ignore_with_log("项目数据返回时窗口已关闭");
        })
        .detach();
    }
}
