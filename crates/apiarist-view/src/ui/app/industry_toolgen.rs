//! 行业工具生成流程：toolgen 预览 / 试用 / 提交。

use serde_json::{json, Value};

use crate::ui::*;

impl ApiaristView {
    /// 行业页「检查工具」：预览（industry/toolgen/preview）。
    pub(crate) fn preview_toolgen(&mut self, pack_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("industry/toolgen/preview", json!({ "packId": pack_id }))
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        let tools = v.get("tools").cloned().unwrap_or(Value::Null);
                        let errors = v.get("errors").cloned().unwrap_or(Value::Null);
                        this.ind_toolgen_result = Some(format!("预览：{tools}\n错误：{errors}"));
                    }
                    Err(e) => {
                        this.status = format!("检查工具预览失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 行业页「检查工具」：试跑（industry/toolgen/trial）。
    pub(crate) fn trial_toolgen(
        &mut self,
        pack_id: String,
        tool_id: String,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "industry/toolgen/trial",
                    json!({ "packId": pack_id, "toolId": tool_id }),
                )
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        let outcome = v.get("outcome").cloned().unwrap_or(Value::Null);
                        let exit = outcome.get("exit").map(|e| e.to_string()).unwrap_or_else(|| "—".into());
                        let stdout_tail = outcome.get("stdoutTail").and_then(|s| s.as_str()).unwrap_or("");
                        let stderr_tail = outcome.get("stderrTail").and_then(|s| s.as_str()).unwrap_or("");
                        let duration = outcome.get("durationMs").map(|d| d.to_string()).unwrap_or_else(|| "—".into());
                        let isolated = outcome.get("isolated").map(|i| i.to_string()).unwrap_or_else(|| "—".into());
                        let mechanism = outcome.get("mechanism").and_then(|m| m.as_str()).unwrap_or("—");
                        this.ind_toolgen_result = Some(format!(
                            "exit: {exit}\ndurationMs: {duration}\nisolated: {isolated}\nmechanism: {mechanism}\n--- stdout ---\n{stdout_tail}\n--- stderr ---\n{stderr_tail}"
                        ));
                    }
                    Err(e) => {
                        this.status = format!("检查工具试跑失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// 行业页「检查工具」：提交（industry/toolgen/submit）。
    pub(crate) fn submit_toolgen(
        &mut self,
        pack_id: String,
        tool_id: String,
        cx: &mut Context<Self>,
    ) {
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "industry/toolgen/submit",
                    json!({ "packId": pack_id, "toolId": tool_id }),
                )
                .await;
            this.update(cx, |this, cx| {
                match r {
                    Ok(v) => {
                        let ok = v
                            .get("ok")
                            .map(|o| o.to_string())
                            .unwrap_or_else(|| "—".into());
                        this.status = format!("检查工具提交：ok={ok}");
                    }
                    Err(e) => {
                        this.status = format!("检查工具提交失败：{e}");
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
