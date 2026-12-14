//! 上下文用量展示与工具状态/生成进度通知。

use serde_json::Value;
use std::time::Instant;

use crate::permission_panel::PermissionItem;
use crate::ui::ctx_meter::{ctx_est_tokens, ctx_pct, ctx_usage_text};
use crate::ui::*;
use crate::*;

/// 按会话统计待裁定授权数：去重后的非空 session_id 个数（跨会话都算）。
pub(crate) fn pending_session_count(permissions: &[PermissionItem]) -> usize {
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for p in permissions {
        if !p.session_id.is_empty() {
            seen.insert(p.session_id.as_str());
        }
    }
    seen.len()
}

impl ApiaristView {
    /// 待确认会话数（rail 徽标与「待确认」计数共用）。
    pub(crate) fn needs_input_count(&self) -> usize {
        pending_session_count(&self.permissions)
    }

    /// 估算进上下文的 token（消息正文字符数 / 4）。内核不提供精确值，
    /// 估算逻辑与百分比夹取统一在 `ui/ctx_meter.rs`，那里有单测。
    fn ctx_est(&self) -> usize {
        ctx_est_tokens(
            self.messages
                .iter()
                .map(|m| m.content.chars().count())
                .sum(),
        )
    }

    /// 会话头上下文用量文本：估算 token / maxTokens。估算值必须标注「估算」。
    pub(crate) fn context_usage_text(&self) -> String {
        ctx_usage_text(self.ctx_est(), self.max_tokens)
    }

    /// 头部进度条百分比（#25，原型 2867 的 `pct`）。`maxTokens` 未知时为 None——
    /// 没有分母就不画条，不画一根看起来像「快满了」的假进度。
    pub(crate) fn context_usage_pct(&self) -> Option<u32> {
        ctx_pct(self.ctx_est(), self.max_tokens)
    }

    /// 检查器「装配」页：上下文分层投影 + token 估算（视图侧估算，非内核精确值）。
    ///
    /// 只列**内核真的拼进 system 的**层。原型还有「行业包语义 / 项目约束」两层，
    /// 但内核从未注入它们——`endpoint/prompt.rs` 的 system 只由配置里的 system 提示
    /// 加命令贡献点拼成，`context::build_messages` 也只吃 system 提示与工作目录。
    /// 摆在那儿只会是两条恒 0 的假条，故不列；内核补上注入后再加回来。
    pub(crate) fn context_layer_rows(&self) -> Vec<(&'static str, String)> {
        let base_chars = apiarist_core::context::system_text(
            apiarist_core::context::DEFAULT_SYSTEM_PROMPT,
            std::path::Path::new(&self.working_dir),
        )
        .chars()
        .count();
        let l1_tok = base_chars / 4;
        let history_chars: usize = self
            .messages
            .iter()
            .map(|m| m.content.chars().count())
            .sum();
        let l2_tok = history_chars / 4;
        let total = l1_tok + l2_tok;
        let max = self
            .max_tokens
            .map(|t| t.to_string())
            .unwrap_or_else(|| "未知".to_string());
        vec![
            (
                "第 1 层 · 内核基座",
                format!("system 提示 + 工作目录边界（≈ {l1_tok} tok）"),
            ),
            (
                "第 2 层 · 会话目标",
                format!("历史 {} 条消息（≈ {l2_tok} tok）", self.messages.len()),
            ),
            ("合计 token 估算", format!("≈ {total} tok / {max}（估算）")),
        ]
    }

    /// 工具进度：先把当前流式文本结转成正式消息，再追加一条工具卡片。
    /// 一轮工具循环里模型可能多次输出文本，不 flush 会全挤进同一个 streaming 气泡。
    pub(crate) fn on_tool_update(&mut self, params: &Value, cx: &mut Context<Self>) {
        // 工具事件按会话归属：非当前会话的卡片不塞进当前消息流，
        // 回到该会话时会从内核重新加载完整消息。
        let event_sid = params
            .get("sessionId")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if !event_sid.is_empty() && self.selected.as_deref() != Some(event_sid) {
            return;
        }
        if let Some(s) = self.streaming.take() {
            let reasoning = self
                .streaming_reasoning
                .take()
                .filter(|r| !r.trim().is_empty());
            if !s.trim().is_empty() || reasoning.is_some() {
                let key = self.next_local_key();
                self.messages.push(MessageItem {
                    key,
                    role: "assistant".into(),
                    kind: None,
                    content: s.clone(),
                    raw_content: s,
                    reasoning,
                    reasoning_open: false,
                    tool_open: false,
                    created_at: chrono::Local::now().to_rfc3339(),
                    payload: None,
                });
            }
            self.streaming = Some(String::new());
        }
        let name = params.get("name").and_then(|v| v.as_str()).unwrap_or("?");
        let phase = params.get("phase").and_then(|v| v.as_str()).unwrap_or("");
        let content = match phase {
            "start" => {
                let args = params
                    .get("arguments")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                format!("▶ 调用工具 {name}\n参数：{}", clip(args, 600))
            }
            _ => {
                let ok = params.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let out = params.get("output").and_then(|v| v.as_str()).unwrap_or("");
                format!(
                    "{} 工具 {name}（ok={}）\n{}",
                    if ok { "✔" } else { "✘" },
                    ok,
                    clip(out, 800)
                )
            }
        };
        let key = self.next_local_key();
        self.messages.push(MessageItem {
            key,
            role: "tool".into(),
            kind: None,
            content: content.clone(),
            raw_content: content,
            reasoning: None,
            reasoning_open: false,
            tool_open: false,
            created_at: chrono::Local::now().to_rfc3339(),
            payload: crate::ui::parse_tool::tool_event_payload(params),
        });
        self.status = if phase == "start" {
            format!("执行工具 {name} …")
        } else {
            format!("工具 {name} 已返回")
        };
        self.msg_scroll.scroll_to_bottom();
        cx.notify();
    }

    /// 回收本帧没有出现的选择句柄：切换会话后旧句柄不再被引用，留着只是白占内存。
    pub(crate) fn reclaim_text_handles(&mut self) {
        if self.live_text_keys.is_empty() {
            self.text_handles.clear();
            return;
        }
        let live: std::collections::HashSet<&str> =
            self.live_text_keys.iter().map(|s| s.as_str()).collect();
        self.text_handles
            .retain(|key, _| live.contains(key.as_str()));
    }

    /// 复制一段文本到系统剪贴板，并在顶栏给一个短时提示。
    pub(crate) fn copy_to_clipboard(&mut self, text: String, cx: &mut Context<Self>) {
        if text.is_empty() {
            return;
        }
        let n = text.chars().count();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.notice = Some(format!("已复制 {n} 字到剪贴板"));
        // 提示代号：定时器**只清自己那条**提示。
        //
        // 这里曾出过一个真实缺陷：定时器到点就无条件 `notice = None`，
        // 于是**先前的**定时器会把**后一次**复制的提示提前清掉——
        // 连续复制两次时，第二条提示可能一闪就没。
        // 用自增代号做「是不是我这条」的判据。
        self.notice_seq += 1;
        let seq = self.notice_seq;
        cx.notify();
        // 提示自动消失：别让「已复制」一直挂在顶栏
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_millis(2500))
                .await;
            this.update(cx, |this, cx| {
                if this.notice_seq == seq {
                    this.notice = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    /// 本地消息（尚未落库）的稳定 key：自增序号，跨渲染稳定。
    pub(crate) fn next_local_key(&mut self) -> String {
        self.local_seq += 1;
        format!("local-{}", self.local_seq)
    }

    /// 实时生成速度：累计字数（含思考）/ 首 delta 起的时间。
    pub(crate) fn note_gen_progress(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let start = *self.gen_start.get_or_insert(now);
        let secs = now.duration_since(start).as_secs_f64();
        let chars = self
            .streaming
            .as_deref()
            .unwrap_or_default()
            .chars()
            .count()
            + self
                .streaming_reasoning
                .as_deref()
                .unwrap_or_default()
                .chars()
                .count();
        if secs > 0.2 && chars > 0 {
            self.status = format!("模型生成中… {:.0} 字/秒", chars as f64 / secs);
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::pending_session_count;
    use crate::permission_panel::PermissionItem;

    fn perm(request_id: &str, session_id: &str) -> PermissionItem {
        PermissionItem {
            request_id: request_id.into(),
            session_id: session_id.into(),
            kind: "exec".into(),
            summary: "summary".into(),
            detail: "detail".into(),
            scope: "once".into(),
        }
    }

    #[test]
    fn counts_distinct_sessions_across_all() {
        let list = vec![perm("r1", "s1"), perm("r2", "s1"), perm("r3", "s2")];
        assert_eq!(pending_session_count(&list), 2);
    }

    #[test]
    fn ignores_empty_list_and_empty_session_id() {
        assert_eq!(pending_session_count(&[]), 0);
        assert_eq!(pending_session_count(&[perm("r1", "")]), 0);
    }
}
