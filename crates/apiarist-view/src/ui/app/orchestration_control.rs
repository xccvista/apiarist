//! 编排运行期控制：task/scope 动作、参数更新、事件日志导出。

use serde_json::json;

use crate::ui::*;

impl ApiaristView {
    /// 导出当前项目的编排事件日志到临时文件，status 显示路径与事件数。
    pub(crate) fn export_orchestration(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let project = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let params = if project.is_empty() {
                json!({})
            } else {
                json!({ "projectId": project })
            };
            let r = client.call("orchestration/export", params).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        let events = v["events"].as_array().map(|a| a.len()).unwrap_or(0);
                        let ts = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        let path = std::env::temp_dir().join(format!("apiarist-orch-{ts}.json"));
                        let body = serde_json::to_string_pretty(&v).unwrap_or_default();
                        match std::fs::write(&path, body) {
                            Ok(_) => {
                                this.status =
                                    format!("已导出 {} 个事件到 {}", events, path.display());
                            }
                            Err(e) => this.status = format!("导出失败：{e}"),
                        }
                    }
                    Err(e) => this.status = format!("导出失败：{e}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Task 终止 / 重试；成功后刷新编排并在 status 提示。
    pub(crate) fn task_action(
        &mut self,
        task_id: String,
        action: &'static str,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let method = if action == "cancel" {
                "orchestration/task/cancel"
            } else {
                "orchestration/task/retry"
            };
            let r = client.call(method, json!({ "taskId": task_id })).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(_) => {
                        this.status = if action == "cancel" {
                            "任务已终止".into()
                        } else {
                            "任务已重试".into()
                        };
                        this.refresh_orchestration(cx);
                    }
                    Err(e) => {
                        this.status = format!("任务操作失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Scope 控制（暂停 / 恢复 / 停止）；成功后刷新编排页。
    pub(crate) fn scope_action(
        &mut self,
        scope_id: String,
        action: &'static str,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    &format!("orchestration/scope/{action}"),
                    json!({ "scopeId": scope_id }),
                )
                .await;
            this.update(cx, |this, cx| {
                if let Err(e) = r {
                    this.status = format!("编排操作失败：{e}");
                    cx.notify();
                } else {
                    this.refresh_orchestration(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// 接管 / 交还：mode=="human" 走 takeover，否则走 release。
    pub(crate) fn scope_control(
        &mut self,
        scope_id: String,
        mode: &'static str,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let method = if mode == "human" {
                "orchestration/scope/takeover"
            } else {
                "orchestration/scope/release"
            };
            let r = client.call(method, json!({ "scopeId": scope_id })).await;
            this.update(cx, |this, cx| {
                if let Err(e) = r {
                    this.status = format!("编排操作失败：{e}");
                    cx.notify();
                } else {
                    this.refresh_orchestration(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    /// 删除编排（第一步）：只把这张卡置为确认态，不发请求。
    pub(crate) fn scope_delete_request(&mut self, scope_id: String, cx: &mut Context<Self>) {
        self.orch_scope_delete = Some(scope_id);
        cx.notify();
    }

    /// 删除编排（取消）：收回确认态，什么都不做。
    pub(crate) fn scope_delete_cancel(&mut self, cx: &mut Context<Self>) {
        self.orch_scope_delete = None;
        cx.notify();
    }

    /// 删除编排（确认）：走既有 `orchestration/scope/delete`。内核是**软删除**
    /// （status → `deleted`），任务与事件留在账本里；刷新后这张卡自然消失。
    pub(crate) fn scope_delete_confirm(&mut self, scope_id: String, cx: &mut Context<Self>) {
        self.orch_scope_delete = None;
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("orchestration/scope/delete", json!({ "scopeId": scope_id }))
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(_) => {
                        this.status = "编排已删除".into();
                        this.refresh_orchestration(cx);
                    }
                    Err(e) => this.status = format!("删除编排失败：{e}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // -- 资产页（需求 §7） ---------------------------------------------------

    /// 参数坞「应用」：只更新 scope 行，不触碰任务（FR-ORCH-15）。
    pub(crate) fn update_scope_params(&mut self, scope_id: String, cx: &mut Context<Self>) {
        if scope_id.is_empty() {
            return;
        }
        let client = self.client.clone();
        let project_id = self.active_project.clone();
        let max_tasks = self
            .orch_edit_max_tasks
            .read(cx)
            .value()
            .trim()
            .parse::<i64>()
            .ok();
        let concurrency = self
            .orch_edit_concurrency
            .read(cx)
            .value()
            .trim()
            .parse::<i64>()
            .ok();
        let budget_ms = self
            .orch_edit_budget_ms
            .read(cx)
            .value()
            .trim()
            .parse::<i64>()
            .ok()
            .map(|v| if v < 1_000 { v * 1_000 } else { v });
        if max_tasks.is_none() && concurrency.is_none() && budget_ms.is_none() {
            self.status = "请至少填写一项参数".into();
            cx.notify();
            return;
        }
        let mut params = json!({ "projectId": project_id, "scopeId": scope_id });
        if let Some(v) = max_tasks {
            params["maxTasks"] = json!(v);
        }
        if let Some(v) = concurrency {
            params["concurrency"] = json!(v);
        }
        if let Some(v) = budget_ms {
            params["budgetMs"] = json!(v);
        }
        cx.spawn(async move |this, cx| {
            let r = client.call("orchestration/scope/update", params).await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.status = "编排参数已更新".into();
                    this.refresh_orchestration(cx);
                }
                Err(e) => {
                    this.status = format!("调整参数失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}
