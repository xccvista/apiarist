//! 提示词发送与模型/effort/temperature 参数切换。

use serde_json::json;

use crate::ui::*;

impl ApiaristView {
    /// 真正发起一轮 prompt（仅在非 busy 时调用）。
    pub(crate) fn send_now(&mut self, session_id: String, text: String, cx: &mut Context<Self>) {
        self.send_prompt(session_id, text, false, cx);
    }

    /// 发起一轮 prompt。`interrupt = true` 时内核先取消该会话的活跃轮
    /// （等它收尾，至多 10s）再执行本轮——「打断即插话」的内核路径，
    /// 不依赖视图侧的 cancel + 重发两次往返。
    pub(crate) fn send_prompt(
        &mut self,
        session_id: String,
        text: String,
        interrupt: bool,
        cx: &mut Context<Self>,
    ) {
        if text.trim().is_empty() {
            return;
        }
        if !text.starts_with('/') && self.block_send_if_model_offline(cx) {
            return;
        }
        self.message_load += 1; // 新发送优先于旧的消息刷新。
                                // 乐观把用户消息插进界面（内核随后也会落库；命令输入除外，内核不落命令）
        if !text.starts_with('/') {
            let key = self.next_local_key();
            self.messages.push(MessageItem {
                key,
                role: "user".into(),
                kind: None,
                content: text.clone(),
                raw_content: text.clone(),
                reasoning: None,
                reasoning_open: false,
                tool_open: false,
                created_at: String::new(),
                payload: None,
            });
        }
        self.msg_scroll.scroll_to_bottom();
        self.streaming = Some(String::new());
        self.streaming_reasoning = None;
        self.gen_start = None;
        self.run_sessions.insert(session_id.clone());
        // busy 只描述当前选中会话；其它会话的运行态由 run_sessions 独立承载。
        if self.selected.as_deref() == Some(session_id.as_str()) {
            self.busy = true;
        }
        self.status = if text.starts_with('/') {
            format!("执行命令 {text} …")
        } else {
            "模型生成中…".into()
        };
        cx.notify();

        let client = self.client.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "session/prompt",
                    json!({ "sessionId": session_id, "text": text, "interrupt": interrupt }),
                )
                .await;
            this.update(cx, |this, cx| {
                this.run_sessions.remove(&session_id);
                if this.selected.as_deref() == Some(session_id.as_str()) {
                    this.busy = false;
                    // 本轮就在眼前跑完，回复不该再算未读；切走过的会话不动游标。
                    this.mark_session_read(session_id.clone(), cx);
                }
                let bg = this.selected.as_deref() != Some(session_id.as_str());
                // 当前会话取界面字段；切走过的会话从 `bg_streams` 取回（#124）。
                let (streamed, streamed_reasoning) = if bg {
                    let (t, r) = crate::ui::app::bg_stream::restore_stream(
                        &mut this.bg_streams,
                        &session_id,
                    );
                    (t.unwrap_or_default(), r.unwrap_or_default())
                } else {
                    (
                        this.streaming.take().unwrap_or_default(),
                        this.streaming_reasoning.take().unwrap_or_default(),
                    )
                };
                match r {
                    Ok(v) => {
                        let reason = v.get("stopReason").and_then(|x| x.as_str()).unwrap_or("?");
                        if reason == "command" {
                            // 内置命令：命令输出已由内核落库，重新拉取本会话消息；
                            // /new 则切到新会话
                            let cmd = v.get("command").and_then(|x| x.as_str()).unwrap_or("");
                            let output = v.get("output").and_then(|x| x.as_str()).unwrap_or("");
                            this.status = format!("[{cmd}] {output}");
                            if let Some(nid) = v.get("newSessionId").and_then(|x| x.as_str()) {
                                let nid = nid.to_string();
                                this.selected = Some(nid.clone());
                                this.messages.clear();
                                this.touch_tab(&nid);
                                this.load_messages(nid, cx);
                            } else {
                                this.load_messages(session_id.clone(), cx);
                            }
                        } else {
                            // 把流式文本转成正式消息（思考内容一并保留，默认折叠）
                            let reasoning = if streamed_reasoning.trim().is_empty() {
                                None
                            } else {
                                Some(streamed_reasoning)
                            };
                            if !bg && (!streamed.trim().is_empty() || reasoning.is_some()) {
                                let key = this.next_local_key();
                                this.messages.push(MessageItem {
                                    key,
                                    role: "assistant".into(),
                                    kind: None,
                                    content: streamed.clone(),
                                    raw_content: streamed,
                                    reasoning,
                                    reasoning_open: false,
                                    tool_open: false,
                                    created_at: String::new(),
                                    payload: None,
                                });
                            }
                            let chars = v.get("chars").and_then(|x| x.as_i64()).unwrap_or(0);
                            let rchars = v
                                .get("reasoningChars")
                                .and_then(|x| x.as_i64())
                                .unwrap_or(0);
                            let speed = this
                                .gen_start
                                .take()
                                .and_then(|start| {
                                    let secs = start.elapsed().as_secs_f64();
                                    let total = (chars + rchars) as f64;
                                    (secs > 0.2 && total > 0.0)
                                        .then(|| format!("，平均 {:.0} 字/秒", total / secs))
                                })
                                .unwrap_or_default();
                            this.status = if bg {
                                // 后台轮次收尾：不能冒充当前会话的状态栏文案。
                                format!("后台会话本轮结束（{reason}）")
                            } else if reason == "cancelled" {
                                format!("已停止（保留 {chars} 字{speed}）")
                            } else if rchars > 0 {
                                format!(
                                    "本轮结束（{reason}，{chars} 字 + 思考 {rchars} 字{speed}）"
                                )
                            } else {
                                format!("本轮结束（{reason}，{chars} 字{speed}）")
                            };
                        }
                    }
                    Err(e) => {
                        // 保留已流出的部分
                        let reasoning = if streamed_reasoning.trim().is_empty() {
                            None
                        } else {
                            Some(streamed_reasoning)
                        };
                        if !bg && (!streamed.trim().is_empty() || reasoning.is_some()) {
                            let key = this.next_local_key();
                            this.messages.push(MessageItem {
                                key,
                                role: "assistant".into(),
                                kind: None,
                                content: streamed.clone(),
                                raw_content: streamed,
                                reasoning,
                                reasoning_open: false,
                                tool_open: false,
                                created_at: String::new(),
                                payload: None,
                            });
                        }
                        // 后台会话的失败不覆盖当前会话的状态栏（文本内核已落库，切回可见）。
                        this.status = if bg {
                            format!("后台会话出错：{e}")
                        } else {
                            format!("出错：{e}")
                        };
                    }
                }
                cx.notify();
                // 内核可能自动改了会话名，刷新一次列表
                this.refresh_sessions(false, cx);
            })
            .ok();
        })
        .detach();
    }

    // -- 底部配置栏 -----------------------------------------------------------

    pub(crate) fn cycle_model(&mut self, cx: &mut Context<Self>) {
        let Some(ep) = self
            .endpoints
            .iter()
            .find(|e| e.id == self.current_endpoint)
            .or_else(|| self.endpoints.iter().find(|e| e.is_default))
            .or_else(|| self.endpoints.first())
            .cloned()
        else {
            return;
        };
        if ep.models.is_empty() {
            self.status = "该端点没有可选模型".into();
            cx.notify();
            return;
        }
        let idx = ep
            .models
            .iter()
            .position(|m| *m == self.current_model)
            .map(|i| (i + 1) % ep.models.len())
            .unwrap_or(0);
        let model = ep.models[idx].clone();
        self.current_model = model.clone();
        self.current_endpoint = ep.id.clone();
        cx.notify();

        let Some(sid) = self.selected.clone() else {
            return;
        };
        let client = self.client.clone();
        let ep_id = ep.id.clone();
        cx.spawn(async move |this, cx| {
            let r = client
                .call(
                    "set_config_option",
                    json!({ "sessionId": sid, "value": { "providerRef": ep_id, "model": model } }),
                )
                .await;
            this.update(cx, |this, cx| {
                match &r {
                    Ok(v) => {
                        if let Some(note) = v.get("config").and_then(|c| c.as_str()) {
                            this.status = note.to_string();
                        }
                    }
                    Err(e) => this.status = format!("切换模型失败：{e}"),
                }
                this.refresh_sessions(false, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub(crate) fn cycle_effort(&mut self, cx: &mut Context<Self>) {
        self.effort_idx = (self.effort_idx + 1) % EFFORTS.len();
        cx.notify();
        self.push_config(cx);
        // 档位可能改写这次选择（如 off → low），重新拉一次实际生效值。
        if let Some(sid) = self.selected.clone() {
            self.refresh_profile(sid, cx);
        }
    }

    pub(crate) fn cycle_temp(&mut self, cx: &mut Context<Self>) {
        self.temp_idx = (self.temp_idx + 1) % TEMPS.len();
        cx.notify();
        self.push_config(cx);
    }
}
