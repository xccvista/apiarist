//! 动作方法：changes（第 1/1 片）。

use serde_json::{json, Value};

use crate::ui::*;

impl ApiaristView {
    /// 未裁定目录数：`changeset/summary` 里 state 为 pending 的目录。
    ///
    /// 这里不再借用 `permissions.len()`：那是待裁定**授权请求**数，两者语义不同。
    pub(crate) fn pending_change_dirs(dirs: &[Value]) -> usize {
        dirs.iter()
            .filter(|d| d.get("state").and_then(Value::as_str).unwrap_or("pending") == "pending")
            .count()
    }

    /// 头部改动 pill 文案（#27，原型 2877）：有待审目录才报计数，
    /// 否则显示「改动已确认」——原型在这个分支画的是绿色 ok pill，不报「0」。
    pub(crate) fn changes_pill_text(pending: usize) -> String {
        if pending > 0 {
            format!("未确认改动 {pending}")
        } else {
            "改动已确认".to_string()
        }
    }

    /// 头部「未确认改动」：真正待审阅的改动集目录数。
    pub(crate) fn pending_changes_text(&self) -> String {
        Self::changes_pill_text(Self::pending_change_dirs(&self.change_dirs))
    }

    /// 头部「待授权」：**当前会话**待裁定的授权请求数（与改动集分开显示）。
    /// 只数本会话——这颗 pill 坐在会话头部，数全局会被读成「这个会话有 N 条要批」。
    /// 「全局有多少会话在等人」由 rail 徽标 `needs_input_count()` 承担，两处各管一层。
    pub(crate) fn pending_auth_text(&self) -> String {
        let n = self
            .permissions
            .iter()
            .filter(|p| self.selected.as_deref() == Some(p.session_id.as_str()))
            .count();
        format!("待授权 {n}")
    }

    /// 只刷新目录汇总：切会话时就让头部计数跟上，不必等打开「改动」页签。
    pub(crate) fn refresh_change_summary(&mut self, cx: &mut Context<Self>) {
        let Some(session_id) = self.selected.clone() else {
            self.change_dirs.clear();
            cx.notify();
            return;
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("changeset/summary", json!({ "sessionId": session_id }))
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        this.change_dirs = v
                            .get("dirs")
                            .and_then(|d| d.as_array())
                            .cloned()
                            .unwrap_or_default();
                    }
                    Err(e) => this.status = format!("加载改动汇总失败：{e}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    // -- 工具与授权 ---------------------------------------------------------

    pub(crate) fn refresh_changes(&mut self, cx: &mut Context<Self>) {
        let Some(session_id) = self.selected.clone() else {
            self.changes = Vec::new();
            self.change_dirs = Vec::new();
            self.changes_cursor = None;
            return;
        };
        // 汇总单独拉一次（头部计数也用它），这里只负责改动明细列表。
        self.refresh_change_summary(cx);
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let list = client
                .call(
                    "changeset/list",
                    json!({ "sessionId": session_id.clone(), "limit": 100 }),
                )
                .await;
            this.update(cx, |this, cx| {
                match list {
                    Ok(v) => {
                        this.changes = v
                            .get("changes")
                            .and_then(|c| c.as_array())
                            .cloned()
                            .unwrap_or_default();
                        this.changes_cursor = v.get("nextCursor").and_then(|c| c.as_i64());
                    }
                    Err(e) => {
                        this.status = format!("加载改动失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 目录级确认/驳回；成功后刷新改动与汇总。
    pub(crate) fn review_change_dir(
        &mut self,
        dir: String,
        decision: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(session_id) = self.selected.clone() else {
            return;
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "changeset/review",
                    json!({ "sessionId": session_id, "dir": dir, "decision": decision }),
                )
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(_) => {
                        this.status = if decision == "approved" {
                            "已确认该目录改动".to_string()
                        } else {
                            "已驳回该目录改动".to_string()
                        };
                        this.refresh_changes(cx);
                    }
                    Err(e) => {
                        this.status = format!("改动确认失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn select_change(&mut self, id: String, cx: &mut Context<Self>) {
        self.changes_selected = Some(id.clone());
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("changeset/get", json!({ "changeId": id }))
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        this.changes_detail = Some(v.get("change").cloned().unwrap_or(v));
                    }
                    Err(e) => {
                        this.status = format!("加载改动详情失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn load_more_changes(&mut self, cx: &mut Context<Self>) {
        let Some(cursor) = self.changes_cursor else {
            return;
        };
        let client = self.client.clone();
        let session_id = self.selected.clone().unwrap_or_default();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "changeset/list",
                    json!({ "sessionId": session_id, "before": cursor }),
                )
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        if let Some(list) = v.get("changes").and_then(|c| c.as_array()) {
                            for item in list {
                                this.changes.push(item.clone());
                            }
                        }
                        this.changes_cursor = v.get("nextCursor").and_then(|c| c.as_i64());
                    }
                    Err(e) => {
                        this.status = format!("加载更多改动失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    // 不用 `use super::*`：父模块的 `crate::ui::*` 会把同名 `test` 宏带进来，
    // 导致 `#[test]` 被递归展开。
    use super::ApiaristView;
    use serde_json::json;

    #[test]
    fn pending_change_dirs_counts_only_pending_dirs() {
        let dirs = vec![
            json!({ "dir": "/a", "state": "pending" }),
            json!({ "dir": "/b", "state": "approved" }),
            json!({ "dir": "/c", "state": "rejected" }),
            json!({ "dir": "/d" }), // 缺字段按 pending 计，与内核 LEFT JOIN 默认值一致
        ];
        assert_eq!(ApiaristView::pending_change_dirs(&dirs), 2);
        assert_eq!(ApiaristView::pending_change_dirs(&[]), 0);
    }

    #[test]
    fn pending_changes_and_auth_text_use_separate_sources() {
        let dirs = vec![json!({ "dir": "/a", "state": "pending" })];
        assert_eq!(ApiaristView::pending_change_dirs(&dirs), 1);
        // 两个口径独立：授权请求数不参与改动集计数。
        assert_eq!(ApiaristView::pending_change_dirs(&[]), 0);
    }

    /// #27：无待审目录时不报「未确认改动 0」，改口「改动已确认」。
    #[test]
    fn changes_pill_text_switches_to_confirmed_when_clean() {
        assert_eq!(ApiaristView::changes_pill_text(0), "改动已确认");
        assert_eq!(ApiaristView::changes_pill_text(1), "未确认改动 1");
        assert_eq!(ApiaristView::changes_pill_text(12), "未确认改动 12");
    }
}
