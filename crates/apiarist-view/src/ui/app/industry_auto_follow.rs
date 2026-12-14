//! 行业自动跟随开关（auto_follow）与工具生成工具列表。

use serde_json::{json, Value};

use crate::ui::*;

impl ApiaristView {
    /// 行业页：读取「自动跟随修订」开关（只传 projectId）。
    pub(crate) fn load_industry_auto_follow(&mut self, cx: &mut Context<Self>) {
        if self.active_project.is_empty() {
            return;
        }
        let client = self.client.clone();
        let project_id = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("industry/auto_follow", json!({ "projectId": project_id }))
                .await;
            this.update(cx, |this, cx| {
                if let Ok(v) = r {
                    this.ind_auto_follow =
                        v.get("enabled").and_then(|e| e.as_bool()).unwrap_or(false);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 行业页：切换「自动跟随修订」开关（传 projectId + enabled）。
    pub(crate) fn toggle_industry_auto_follow(&mut self, cx: &mut Context<Self>) {
        if self.active_project.is_empty() {
            self.notice = Some("未选择项目".into());
            cx.notify();
            return;
        }
        let new_val = !self.ind_auto_follow;
        let client = self.client.clone();
        let project_id = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "industry/auto_follow",
                    json!({ "projectId": project_id, "enabled": new_val }),
                )
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        this.ind_auto_follow = v
                            .get("enabled")
                            .and_then(|e| e.as_bool())
                            .unwrap_or(new_val);
                        this.notice = Some(if this.ind_auto_follow {
                            "已开启自动跟随修订".into()
                        } else {
                            "已关闭自动跟随修订".into()
                        });
                    }
                    Err(e) => {
                        this.notice = Some(format!("自动跟随修订失败：{e}"));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 行业页「检查工具」：从选中包的 draft.data / revision.data 取 toolgen 数组。
    pub(crate) fn toolgen_tools(&self) -> Vec<Value> {
        let Some(detail) = &self.ind_detail else {
            return Vec::new();
        };
        let data = detail
            .get("draft")
            .and_then(|d| d.get("data"))
            .or_else(|| detail.get("revision").and_then(|r| r.get("data")))
            .cloned()
            .unwrap_or(Value::Null);
        data.get("toolgen")
            .and_then(|t| t.as_array())
            .cloned()
            .unwrap_or_default()
    }
}
