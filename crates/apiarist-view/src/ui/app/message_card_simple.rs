//! 消息卡渲染：user / assistant / plan / tool / approval。

use chrono::Utc;
use gpui_kit::InteractiveElement;
use gpui_kit::StatefulInteractiveElement;

use super::message_card_widgets::{assistant_avatar, colored_line, plain_text, pre_block, tag};
use super::message_cards::{plan_items, CardKind};
use super::message_cards::{pretty, text_field};
use crate::ui::helpers_view::message_kind_label;
use crate::ui::parse_tool::mcp_tool_source;
use crate::ui::*;

impl ApiaristView {
    pub(crate) fn render_simple_card(
        &mut self,
        kind: CardKind,
        view: &Entity<Self>,
        m: &MessageItem,
        order: u64,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let payload = m.payload.as_ref();
        match kind {
            CardKind::User | CardKind::Assistant | CardKind::Text => {
                // 用户气泡保持纯文本原样（输入什么显示什么）；模型输出走
                // markdown 块级渲染（2026-12-12 排版异常修复，方案 B）。
                let body: AnyElement = if kind == CardKind::User {
                    let plain =
                        self.selectable(format!("msg-{}", m.key), m.content.clone(), order, cx);
                    div()
                        .whitespace_normal()
                        .text_sm()
                        .text_color(rgb(TEXT))
                        .child(plain)
                        .into_any()
                } else {
                    self.markdown_bubble(&m.key, &m.content, order, cx)
                };
                let bubble: AnyElement = div()
                    .max_w(px(760.))
                    .px_3()
                    .py_2()
                    .rounded_md()
                    .text_color(rgb(TEXT))
                    .bg(rgb(if kind == CardKind::User {
                        USER_BUBBLE
                    } else {
                        BOT_BUBBLE
                    }))
                    .child(body)
                    .into_any();
                // #44：只有 assistant 带头像（原型 2893 也只给 assistant 画 .avatar），
                // user 气泡保持右对齐、不加标记。
                let card: AnyElement = if kind == CardKind::Assistant {
                    div()
                        .flex()
                        .flex_row()
                        .items_start()
                        .gap_2()
                        .child(assistant_avatar())
                        .child(bubble)
                        .into_any()
                } else {
                    bubble
                };
                vec![card]
            }
            CardKind::Plan => {
                let items = plan_items(&m.content, payload);
                if items.is_empty() {
                    vec![plain_text(&m.content)]
                } else {
                    items
                        .into_iter()
                        .map(|(label, done)| {
                            colored_line(
                                &format!("{} {}", if done { "☑" } else { "☐" }, label),
                                if done { OK } else { TEXT },
                            )
                        })
                        .collect()
                }
            }
            CardKind::Tool => self.tool_card_body(view, m, cx),
            CardKind::Approval => {
                // 有待确认卡片时拉起秒级 tick，让倒计时真的往下走（#50①）。
                self.ensure_approval_tick(cx);
                self.approval_card_body(view, m)
            }
            _ => Vec::new(),
        }
    }

    fn tool_card_body(
        &mut self,
        view: &Entity<Self>,
        m: &MessageItem,
        _cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let payload = m.payload.as_ref();
        let name = payload
            .map(|p| text_field(p, &["tool", "name"]))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| message_kind_label(&m.role, m.kind.as_deref()).to_string());
        let status = payload
            .map(|p| text_field(p, &["status"]))
            .unwrap_or_else(|| "done".into());
        // MCP 工具名形如 `{server}__{tool}`（内核注册时拼接），标题给出工具名、标签给出 server 来源。
        let source = mcp_tool_source(&name);
        let shown = source.map(|(_, tool)| tool).unwrap_or(name.as_str());
        let mut header = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .text_xs()
            .text_color(rgb(MUTED))
            .child(SharedString::from(format!("{shown} · {status}")));
        if let Some((server, _)) = source {
            header = header.child(tag(&format!("MCP · {server}"), ACCENT));
        }
        let mut out = vec![header.into_any()];
        if m.tool_open {
            let args = payload.and_then(|p| p.get("args").or_else(|| p.get("arguments")));
            out.push(pre_block("ARGS", &pretty(args, &m.content)));
            if let Some(diff) = payload.and_then(|p| p.get("diff")).and_then(|v| v.as_str()) {
                out.push(pre_block("DIFF", diff));
            }
            if let Some(result) = payload.and_then(|p| p.get("result")) {
                out.push(pre_block("RESULT", &pretty(Some(result), "")));
            }
        }
        let toggle_view = view.clone();
        let toggle_key = m.key.clone();
        let label = if m.tool_open {
            "收起参数"
        } else {
            "展开 ARGS / RESULT"
        };
        out.push(
            div()
                .id(format!("tool-toggle-{}", m.key))
                .debug_selector(|| format!("tool-toggle-{}", m.key))
                .text_xs()
                .text_color(rgb(ACCENT))
                .cursor_pointer()
                .on_click(move |_, _, cx| {
                    AppContext::update_entity(cx, &toggle_view, |this, cx| {
                        this.toggle_tool_card(toggle_key.clone());
                        cx.notify();
                    });
                })
                .child(label)
                .into_any(),
        );
        out
    }

    fn approval_card_body(&self, view: &Entity<Self>, m: &MessageItem) -> Vec<AnyElement> {
        let payload = m.payload.as_ref();
        let status = payload
            .map(|p| text_field(p, &["status"]))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "pending".into());
        let detail = payload
            .map(|p| text_field(p, &["reason", "summary", "detail"]))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| m.content.clone());
        let mut out = vec![plain_text(&detail)];
        let scope = payload
            .map(|p| text_field(p, &["scopeLabel", "scope"]))
            .unwrap_or_default();
        if !scope.is_empty() {
            out.push(colored_line(&format!("授权范围：{scope}"), MUTED));
        }
        out.push(colored_line(
            approval_status_label(&status),
            if status == "pending" { WARN } else { OK },
        ));
        if status != "pending" {
            return out;
        }
        // 倒计时（#50①）：截止时刻由内核写在 payload 里，视图只读不回算；
        // 老卡片没有这个字段就整行不画，不拿本地时钟编一个假的截止点。
        let countdown = countdown_text(payload, Utc::now().timestamp_millis());
        if !countdown.is_empty() {
            out.push(colored_line(&countdown, MUTED));
        }
        let request_id = payload
            .map(|p| text_field(p, &["requestId", "request_id"]))
            .unwrap_or_default();
        if request_id.is_empty() {
            return out;
        }
        for (decision, label) in [
            ("allow_once", "允许一次"),
            ("allow_session", "本会话允许"),
            ("deny", "拒绝"),
        ] {
            let v = view.clone();
            let rid = request_id.clone();
            out.push(
                div()
                    .id(format!("appr-{}-{decision}", m.key))
                    .debug_selector(|| format!("appr-{}-{decision}", m.key))
                    .text_xs()
                    .text_color(rgb(if decision == "deny" { DANGER } else { ACCENT }))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        AppContext::update_entity(cx, &v, |this, cx| {
                            this.reply_permission(rid.clone(), decision, cx);
                        });
                    })
                    .child(label)
                    .into_any(),
            );
        }
        out
    }
}

/// 授权卡的中文档位。抽成模块级纯函数是为了能单测——渲染路径依赖 gpui 上下文。
///
/// `cancelled` 必须与「已拒绝」分档：它是本轮取消后裁定作废，不是用户点的拒绝，
/// 合并显示会让用户以为是自己拒的（清单 #50②）。
pub(crate) fn approval_status_label(status: &str) -> &'static str {
    match status {
        "pending" => "等待确认",
        "once" => "已允许一次",
        "session" => "本会话已允许",
        "timeout" => "超时 · 按拒绝处理",
        "cancelled" => "已取消",
        _ => "已拒绝",
    }
}
