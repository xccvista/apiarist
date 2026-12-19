//! 内核推送事件到视图状态的转换循环。

use apiarist_core::client::KernelEvent;
use tokio::sync::mpsc;

use crate::permission_panel::{drop_permission, upsert_permission, PermissionItem};
use crate::shell;
use crate::ui::*;

pub(crate) fn init_event_task(
    mut events: mpsc::UnboundedReceiver<KernelEvent>,
    cx: &mut Context<ApiaristView>,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        while let Some(ev) = events.recv().await {
            match ev {
                KernelEvent::Ready => {
                    this.update(cx, |this, cx| {
                        this.connected = true;
                        this.overlay.kernel_restarting = false;
                        this.status = "已连接内核".into();
                        cx.notify();
                        // 首次连接：全量快照 + 游标追平，保证界面与内核一致。
                        this.refresh_all_snapshots(cx);
                        this.catch_up_events(cx);
                    })
                    .ok();
                }
                KernelEvent::Reconnected => {
                    this.update(cx, |this, cx| {
                        this.connected = true;
                        this.overlay.kernel_restarting = false;
                        this.status = "已重连内核，正在恢复事件…".into();
                        cx.notify();
                        if this.active_project.is_empty() {
                            this.load_projects(true, cx);
                        } else if this.view == shell::View::Knowledge || this.on_chain() {
                            this.refresh_knowledge(cx);
                        }
                        // 重连不再整页重载：只按本地游标拉增量事件。
                        this.catch_up_events(cx);
                        // 草稿与待审批卡片以内核库为准重新对齐。
                        this.load_persisted_state(cx);
                    })
                    .ok();
                }
                KernelEvent::Notification { method, params } => {
                    this.update(cx, |this, cx| {
                        match method.as_str() {
                            "session/update" => {
                                // 流式增量按会话归属：切走的旧会话不再拼进当前气泡，而是攒进
                                // `bg_streams`，切回时原样恢复成预览（#124）。
                                // 缺 sessionId 的旧内核事件按当前会话处理（兼容）。
                                let event_sid = params
                                    .get("sessionId")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                let delta = params.get("delta");
                                let text =
                                    delta.and_then(|d| d.get("text")).and_then(|t| t.as_str());
                                let reasoning = delta
                                    .and_then(|d| d.get("reasoning"))
                                    .and_then(|t| t.as_str());
                                let for_selected = event_sid.is_empty()
                                    || this.selected.as_deref() == Some(event_sid);
                                if !for_selected {
                                    // 后台会话：只累积预览，不动当前界面的滚动位置与状态栏。
                                    // 走到这里 `event_sid` 必然非空（空 id 已按当前会话处理）。
                                    if let Some(t) = text {
                                        this.bg_streams
                                            .entry(event_sid.to_string())
                                            .or_default()
                                            .push_text(t);
                                    }
                                    if let Some(r) = reasoning {
                                        this.bg_streams
                                            .entry(event_sid.to_string())
                                            .or_default()
                                            .push_reasoning(r);
                                    }
                                    cx.notify();
                                    return;
                                }
                                if let Some(text) = text {
                                    this.streaming
                                        .get_or_insert_with(String::new)
                                        .push_str(text);
                                    this.msg_scroll.scroll_to_bottom();
                                    this.note_gen_progress(cx);
                                }
                                if let Some(text) = reasoning {
                                    this.streaming_reasoning
                                        .get_or_insert_with(String::new)
                                        .push_str(text);
                                    this.msg_scroll.scroll_to_bottom();
                                    this.note_gen_progress(cx);
                                }
                            }
                            "orchestration/event" => {
                                // outbox 推送：只在编排页时刷新，其他视图保持安静。
                                if this.view == shell::View::Orchestration {
                                    this.refresh_orchestration(cx);
                                }
                            }
                            "session/checks" => {
                                // 后台在线模型校验的结果（非阻塞）
                                if let Some(detail) = params
                                    .get("model")
                                    .and_then(|m| m.get("detail"))
                                    .and_then(|d| d.as_str())
                                {
                                    this.status = format!("模型校验：{detail}");
                                    cx.notify();
                                }
                            }
                            "permission/request" => {
                                let item = PermissionItem::from_params(&params);
                                this.status = format!("等待授权：{}", item.summary);
                                upsert_permission(&mut this.permissions, item);
                                cx.notify();
                            }
                            "permission/resolved" => {
                                // 轮次取消 / 授权超时：内核已撤销请求，面板同步消失
                                let rid = params
                                    .get("requestId")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("");
                                drop_permission(&mut this.permissions, rid);
                                // 会话流里那张持久卡片跟着落终态（#50①）：否则倒计时走到 0
                                // 之后卡片仍停在「等待确认」摆着三个死按钮。
                                if let Some(status) = resolved_card_status(&params) {
                                    settle_approval_card(&mut this.messages, rid, status);
                                }
                                // F1：最后一条授权请求被裁定/撤销后清掉状态栏残留，
                                // 否则永远停在「等待授权：…」。
                                if this.permissions.is_empty()
                                    && this.status.starts_with("等待授权：")
                                {
                                    this.status = "无待授权请求".into();
                                }
                                cx.notify();
                            }
                            "tool/update" => {
                                this.on_tool_update(&params, cx);
                            }
                            _ => {}
                        }
                    })
                    .ok();
                }
                KernelEvent::Disconnected { reason } => {
                    this.update(cx, |this, cx| {
                        this.intake.reset();
                        this.connected = false;
                        this.overlay.nav_more_open = false;
                        this.reader.invalidate();
                        this.reader.selection += 1;
                        this.reader.detail += 1;
                        this.status = format!("连接断开，正在重连：{reason}");
                        // 旧连接的流式增量不能拼到重连后的新轮次里。
                        this.streaming = None;
                        this.streaming_reasoning = None;
                        this.bg_streams.clear();
                        // 连接断开后这些运行不会再有收尾回调，阶段标记必须清零。
                        this.run_sessions.clear();
                        this.busy = false;
                        cx.notify();
                    })
                    .ok();
                }
            }
        }
    })
}
