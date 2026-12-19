//! 动作方法：inbox（第 1/1 片）。

use serde_json::json;

use crate::ui::*;
use apiarist_core::logging::LogErr;

impl ApiaristView {
    /// 刷新收件箱待决计数（按当前项目过滤）。
    pub(crate) fn refresh_inbox_pending(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let project_id = self.active_project.clone();
        let project_ticket = self.reader.project_request;
        cx.spawn(async move |this, cx| {
            let params = if project_id.is_empty() {
                json!({})
            } else {
                json!({ "projectId": project_id })
            };
            let r = client.call("inbox/count", params).await;
            this.update(cx, |this, cx| {
                if project_ticket != this.reader.project_request
                    || this.active_project != project_id
                {
                    return;
                }
                if let Ok(v) = r {
                    this.inbox_pending = v.get("pending").and_then(|p| p.as_i64()).unwrap_or(0);
                    cx.notify();
                }
            })
            .ignore_with_log("项目数据返回时窗口已关闭");
        })
        .detach();
    }

    pub(crate) fn refresh_inbox(&mut self, cx: &mut Context<Self>) {
        let project_ticket = self.reader.project_request;
        let client = self.client.clone();
        let filter = self.inbox_filter.clone();
        // A4：列表必须与 rail 徽标同源——徽标显式传 projectId，这里此前靠内核的
        // 「活动项目」兜底，切换项目后两边会短暂（甚至长期）不一致。
        let project_id = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let projects = client.call("project/list", json!({})).await;
            let mut params = json!({});
            if !project_id.is_empty() {
                params["projectId"] = json!(project_id);
            }
            if filter == "deferred" {
                params["state"] = json!("deferred");
            } else if filter != "all" {
                params["kind"] = json!(filter);
            }
            let listed = client.call("inbox/list", params).await;
            this.update(cx, |this, cx| {
                if project_ticket != this.reader.project_request {
                    return;
                }
                if let Ok(v) = &projects {
                    this.apply_project_list(v, cx);
                }
                if this.active_project != project_id {
                    this.refresh_inbox(cx);
                    return;
                }
                match listed {
                    Ok(v) => {
                        this.inbox_items = v["items"].as_array().cloned().unwrap_or_default();
                        this.inbox_pending = v["pending"].as_i64().unwrap_or(0);
                    }
                    Err(e) => this.status = format!("读取收件箱失败：{e}"),
                }
                cx.notify();
            })
            .ignore_with_log("项目数据返回时窗口已关闭");
        })
        .detach();
    }

    pub(crate) fn set_inbox_filter(&mut self, kind: &'static str, cx: &mut Context<Self>) {
        self.inbox_filter = kind.to_string();
        self.refresh_inbox(cx);
    }

    pub(crate) fn inbox_decide(
        &mut self,
        item_id: String,
        state: &'static str,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("inbox/decide", json!({ "itemId": item_id, "state": state }))
                .await;
            this.update(cx, |this, cx| match r {
                Ok(_) => {
                    this.status = format!("收件箱裁定：{state}");
                    this.refresh_inbox(cx);
                }
                Err(e) => {
                    this.status = format!("收件箱裁定失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 批量裁定当前项目全部待决（沿用页面的类型筛选）。
    pub(crate) fn inbox_decide_batch(&mut self, state: &'static str, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let kind = self.inbox_filter.clone();
        cx.spawn(async move |this, cx| {
            let mut params = json!({ "allPending": true, "state": state });
            if kind != "all" {
                params["kind"] = json!(kind);
            }
            let r = client.call("inbox/decide_batch", params).await;
            this.update(cx, |this, cx| match r {
                Ok(v) => {
                    let decided = v["decided"].as_i64().unwrap_or(0);
                    let failed = v["items"]
                        .as_array()
                        .map(|items| {
                            items
                                .iter()
                                .filter(|i| !i["ok"].as_bool().unwrap_or(false))
                                .count()
                        })
                        .unwrap_or(0);
                    this.status = if failed > 0 {
                        format!("批量裁定：{decided} 条，{failed} 条未执行（见收件箱）")
                    } else {
                        format!("批量裁定：{decided} 条")
                    };
                    this.refresh_inbox(cx);
                }
                Err(e) => {
                    this.status = format!("批量裁定失败：{e}");
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }
}
