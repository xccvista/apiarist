//! 输入框草稿（暂存/恢复/清除）、发送前拦截与取消运行。

use serde_json::json;

use crate::ui::*;

impl ApiaristView {
    /// 发送前在线门禁：true = 已阻止（原因写入 status）。只用已有探活结果。
    pub(crate) fn block_send_if_model_offline(&mut self, cx: &mut Context<Self>) -> bool {
        match self.current_endpoint_online() {
            Some(true) => false,
            Some(false) => {
                self.status = "模型离线：已阻止发送，请切换模型或检查服务".into();
                cx.notify();
                true
            }
            None => {
                match self.active_endpoint_id().map(|s| s.to_string()) {
                    None => {
                        self.status = "未配置模型端点：请先配置模型".into();
                    }
                    Some(ep) => {
                        let checking = self
                            .model_checks
                            .get(&ep)
                            .map(|s| s.checking)
                            .unwrap_or(false);
                        if !checking {
                            self.check_endpoint(ep, cx);
                        }
                        self.status = "尚未确认模型在线：正在检测，请稍后重试".into();
                    }
                }
                cx.notify();
                true
            }
        }
    }

    /// 把当前输入框内容存进上一个会话的草稿（切走前调用）。
    /// 内存 HashMap 是快路径，同时异步写内核库以便跨内核重启恢复。
    pub(crate) fn stash_current_draft(&mut self, cx: &App) {
        let Some(prev) = self.selected.clone() else {
            return;
        };
        let text = self.input_state.read(cx).value().to_string();
        if text.trim().is_empty() {
            self.drafts.remove(&prev);
        } else {
            self.drafts.insert(prev.clone(), text.clone());
        }
        let client = self.client.clone();
        cx.background_executor()
            .spawn(async move {
                let _ = client
                    .call("draft/set", json!({ "sessionId": prev, "text": text }))
                    .await;
            })
            .detach();
    }

    /// 异步清除某会话的草稿（发送成功 / 会话删除时调用）。
    pub(crate) fn clear_draft_in_store(&self, session_id: &str, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let sid = session_id.to_string();
        cx.spawn(async move |_this, _cx| {
            let _ = client
                .call("draft/set", json!({ "sessionId": sid, "text": "" }))
                .await;
        })
        .detach();
    }

    /// 切到某会话后恢复它的草稿；没有草稿则清空，避免把上一会话的文字带过去。
    pub(crate) fn restore_draft(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.drafts.get(id).cloned().unwrap_or_default();
        let input = self.input_state.clone();
        cx.update_entity(&input, |state, state_cx| {
            state.replace_all(text, window, state_cx);
        });
    }

    /// 清空输入框（异步回调里没有 window，只能从当前活动窗口借一次）。
    ///
    /// 删除当前会话后必须清掉它的未发送草稿，否则残留文字会被误发到
    /// 自动选中的另一个会话。
    pub(crate) fn clear_composer_on_active_window(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = cx.active_window() else {
            return;
        };
        let input = self.input_state.clone();
        let _ = handle.update(cx, |_, window, cx| {
            input.update(cx, |state, state_cx| {
                state.replace_all("", window, state_cx);
            });
        });
    }

    pub(crate) fn do_send(
        &mut self,
        session_id: String,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        if !text.starts_with('/') && self.block_send_if_model_offline(cx) {
            return;
        }

        // 清空输入框（replace_all 需要 window 与输入框自己的 Context）
        let input = self.input_state.clone();
        cx.update_entity(&input, |state, state_cx| {
            state.replace_all("", window, state_cx);
        });
        // 已发送：该会话不再保留草稿（内存 + 内核库）
        self.drafts.remove(&session_id);
        self.clear_draft_in_store(&session_id, cx);

        // 只拦这个会话自己的运行；别的会话仍在进行时不阻断当前会话发送。
        if self.run_sessions.contains(&session_id) {
            // 插话（v26）：走内核 interrupt 路径——内核先取消活跃轮并等它收尾，
            // 再执行本条。取消与重发合并为一次 RPC，不再依赖 cancel_run 往返。
            self.send_prompt(session_id, text, true, cx);
            return;
        }
        self.send_now(session_id, text, cx);
    }

    /// 停止当前选中会话正在进行的生成（部分文本保留）。
    pub(crate) fn cancel_run(&mut self, cx: &mut Context<Self>) {
        let Some(sid) = self.selected.clone() else {
            return;
        };
        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call("session/cancel", json!({ "sessionId": sid }))
                .await;
            if let Err(e) = r {
                this.update(cx, |this, cx| {
                    this.status = format!("停止失败：{e}");
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }
}
