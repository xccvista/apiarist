//! 会话选择、消息加载与页签切换。

use serde_json::json;

use crate::ui::*;
use crate::*;

impl ApiaristView {
    /// 切走前把当前会话正在生成的预览收进 `bg_streams`（#124）。
    /// 必须在改写 `selected` 之前调用：收的是「此刻选中」的那个会话。
    pub(crate) fn stash_active_stream(&mut self) {
        let Some(prev) = self.selected.clone() else {
            return;
        };
        let text = self.streaming.take();
        let reasoning = self.streaming_reasoning.take();
        crate::ui::app::bg_stream::stash_stream(&mut self.bg_streams, &prev, text, reasoning);
    }

    pub(crate) fn select_session(&mut self, id: String, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.sess_list.awaiting_selection) {
            self.sess_list.sync_draft = true;
        }
        self.stash_current_draft(cx);
        self.stash_active_stream();
        if self.view == shell::View::Sessions {
            self.intake.reset();
        }
        self.selected = Some(id.clone());
        // #130 打开即已读：游标交给内核推进，徽标本地先归零，不等下一轮列表刷新。
        self.mark_session_read(id.clone(), cx);
        // busy 是「当前选中会话是否在运行」的镜像，不是全局互斥锁。
        self.busy = self.run_sessions.contains(&id);
        self.messages.clear();
        // 该会话若在后台生成，预览原样回填；没有缓冲就是 None（与普通切换一致）。
        let (bg_text, bg_reasoning) =
            crate::ui::app::bg_stream::restore_stream(&mut self.bg_streams, &id);
        self.streaming = bg_text;
        self.streaming_reasoning = bg_reasoning;
        self.gen_start = None;
        // 切会话后回到消息页签，并清空上一个会话的改动缓存。
        self.session_tab = "messages".to_string();
        self.changes.clear();
        self.changes_cursor = None;
        self.changes_selected = None;
        self.changes_detail = None;
        self.change_dirs.clear();
        // 检查器数据按会话缓存；换会话必须重取，否则资产/授权页显示上一个会话的内容。
        self.inspector = crate::ui::app::inspector_data::InspectorData::default();
        let insp_tab = self.inspector_tab.clone();
        if !matches!(insp_tab.as_str(), "assembly" | "changes") {
            self.load_inspector_tab(&insp_tab, cx);
        }
        // 头部「临时资产」pill 要数当前会话的 scratch，切会话时就把会话资产取回来。
        self.load_inspector_tab("assets", cx);
        // 底栏「工具」pill 数 MCP 清单（`_apiarist/mcp/list`），同样要预取，否则恒显「未接入」。
        self.load_inspector_tab("caps", cx);
        self.touch_tab(&id);
        cx.notify();
        // 同步底部配置栏显示为该会话的模型
        if let Some(s) = self.sessions.iter().find(|s| s.id == id) {
            if let Some(ep) = &s.provider_ref {
                self.current_endpoint = ep.clone();
            }
            if !s.model.is_empty() && s.model != "-" {
                self.current_model = s.model.clone();
            }
            self.working_dir = s.working_dir.clone();
        }
        self.load_messages(id.clone(), cx);
        self.load_session_progress(id, cx);
        // 头部「未确认改动」在切会话时就要对，不等用户打开改动页签。
        self.refresh_change_summary(cx);
    }

    /// 从内核拉取会话消息（选中会话、命令执行后都会走这里）。
    pub(crate) fn load_messages(&mut self, session_id: String, cx: &mut Context<Self>) {
        let client = self.client.clone();
        let sid = session_id.clone();
        self.message_load += 1;
        let ticket = self.message_load;
        cx.spawn(async move |this, cx| {
            let r = client
                .call("session/load", json!({ "sessionId": session_id }))
                .await;
            this.update(cx, |this, cx| {
                if this.message_load != ticket || this.selected.as_deref() != Some(&session_id) {
                    return;
                }
                match r {
                    Ok(v) => {
                        if let Some(wd) = v["session"]["working_dir"].as_str() {
                            this.working_dir = wd.to_string();
                        }
                        this.messages = parse_messages(&v);
                        this.msg_scroll.scroll_to_bottom();
                    }
                    Err(e) => this.status = format!("载入会话失败：{e}"),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
        self.refresh_profile(sid, cx);
    }

    pub(crate) fn set_session_tab(&mut self, tab: &str, cx: &mut Context<Self>) {
        if self.session_tab == tab {
            return;
        }
        self.session_tab = tab.to_string();
        if tab == "changes" {
            self.refresh_changes(cx);
        }
        cx.notify();
    }
}
