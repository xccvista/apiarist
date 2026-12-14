//! 编排混沌实验：注入一次故障 / 回放历史故障。
//!
//! 与 `orchestration_control` 分开：那边改的是真实运行状态（暂停/恢复/取消、
//! 改参数、导出日志），这边只在内核里制造故障用于压测，且失败不应影响真实任务。

use serde_json::{json, Value};

use crate::ui::*;

impl ApiaristView {
    /// 混沌注入：调用 orchestration/chaos。
    pub(crate) fn run_chaos(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let project_id = self.active_project.clone();
        let kind = self.chaos_kind.read(cx).value().to_string();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "orchestration/chaos",
                    json!({ "projectId": project_id, "kind": kind }),
                )
                .await;
            this.update(cx, |this, cx| {
                this.chaos_result = match r {
                    Ok(v) => format!(
                        "注入完成：affected={}",
                        v.get("affected").cloned().unwrap_or(Value::Null)
                    ),
                    Err(e) => format!("注入失败：{e}"),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 混沌回放：调用 orchestration/chaos/replay。
    pub(crate) fn run_chaos_replay(&mut self, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let project_id = self.active_project.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "orchestration/chaos/replay",
                    json!({ "projectId": project_id }),
                )
                .await;
            this.update(cx, |this, cx| {
                this.chaos_result = match r {
                    Ok(v) => format!(
                        "回放完成：replayed={}",
                        v.get("replayed").cloned().unwrap_or(Value::Null)
                    ),
                    Err(e) => format!("回放失败：{e}"),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
