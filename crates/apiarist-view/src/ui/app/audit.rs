//! 动作方法：audit（第 1/1 片）。

use serde_json::json;

use crate::ui::*;

impl ApiaristView {
    pub(crate) fn refresh_audit(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let action = self.audit_action.clone();
        let project = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let mut params = json!({ "limit": 300 });
            if action != "all" {
                params["action"] = json!(action);
            }
            params["projectId"] = json!(project);
            let r = client.call("audit/list", params).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        this.audit_events = v["events"].as_array().cloned().unwrap_or_default();
                        this.audit_total = v["total"].as_i64().unwrap_or(0);
                    }
                    Err(e) => this.status = format!("读取审计失败：{e}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn set_audit_action(&mut self, action: &'static str, cx: &mut Context<Self>) {
        self.audit_action = action.to_string();
        self.refresh_audit(cx);
    }

    // -- 能力中心（插件 / Skill，需求 §12） ---------------------------------

    /// 审计链完整性验证：audit/export 取全量事件 → audit/verify 校验哈希链。
    pub(crate) fn verify_audit(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let project_id = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let exported = client.call("audit/export", json!({})).await;
            let events = match exported {
                Ok(v) => v["events"].clone(),
                Err(e) => {
                    this.update(cx, |this, cx| {
                        this.status = format!("验证前导出失败：{e}");
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };
            let r = client
                .call(
                    "audit/verify",
                    json!({ "events": events, "alert": true, "projectId": project_id }),
                )
                .await;
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    let ok = v["ok"].as_bool().unwrap_or(false);
                    let checked = v["checked"].as_i64().unwrap_or(0);
                    this.status = if ok {
                        format!("审计链完整：{checked} 条")
                    } else {
                        format!(
                            "审计链断裂 @ #{}：{}",
                            v["brokenAt"].as_i64().unwrap_or(-1),
                            v["reason"].as_str().unwrap_or("")
                        )
                    };
                    if v["alerted"].as_bool().unwrap_or(false) {
                        this.refresh_inbox_pending(cx);
                    }
                    this.audit_verify = Some(v);
                    cx.notify();
                }
                Err(e) => {
                    this.status = format!("审计链验证失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 导出当前筛选的审计事件到临时目录 JSON 文件。
    pub(crate) fn export_audit(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let action = self.audit_action.clone();
        cx.spawn(async move |this, cx| {
            let mut params = json!({});
            if action != "all" {
                params["action"] = json!(action);
            }
            let r = client.call("audit/export", params).await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        let count = v
                            .get("events")
                            .and_then(|e| e.as_array())
                            .map(|a| a.len())
                            .unwrap_or(0);
                        let ts = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(0);
                        let path = std::env::temp_dir().join(format!("apiarist-audit-{ts}.json"));
                        match std::fs::write(
                            &path,
                            serde_json::to_string_pretty(&v).unwrap_or_default(),
                        ) {
                            Ok(_) => {
                                this.status =
                                    format!("已导出 {} 条事件到 {}", count, path.display());
                            }
                            Err(e) => {
                                this.status = format!("导出失败：{e}");
                            }
                        }
                    }
                    Err(e) => {
                        this.status = format!("导出失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
