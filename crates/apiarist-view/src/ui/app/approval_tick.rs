//! 会话流 approval 卡倒计时的秒级 tick（#50①）。
//!
//! 链由渲染 approval 卡时拉起，**有在倒数的卡才跑**：每秒 `cx.notify()` 一次，让
//! `approval_card_body` 重新取数。下一次 tick 发现没有活的截止时刻（卡片落了终态、
//! 切了会话、消息被重载）就自己把代号清零收摊——不留常驻定时器。
//!
//! `approval_tick_seq` 是链的代号：0 表示没在跑，非 0 表示该代号的链在跑，
//! 拉新链时旧链下一拍发现代号不符即自行退出（同 `context_tool_status.rs` 的 notice 代号防串台）。
//! `update` 返回 `Err` 即视图实体已释放，链同样直接退出。

use chrono::Utc;

use crate::ui::*;

/// 倒数间隔。一秒一次重绘只在存在待确认授权卡期间发生，卡片落终态后链即停。
const APPROVAL_TICK: std::time::Duration = std::time::Duration::from_millis(1000);

impl ApiaristView {
    /// 拉起倒计时链，幂等：链已在跑、或压根没有值得倒数的卡，都不做任何事。
    pub(crate) fn ensure_approval_tick(&mut self, cx: &mut Context<Self>) {
        if self.approval_tick_seq != 0 {
            return;
        }
        if !has_live_countdown(&self.messages, Utc::now().timestamp_millis()) {
            return;
        }
        self.approval_tick_seq += 1;
        let seq = self.approval_tick_seq;
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(APPROVAL_TICK).await;
            let Ok(true) = this.update(cx, |this, cx| {
                if this.approval_tick_seq != seq {
                    return false;
                }
                if !has_live_countdown(&this.messages, Utc::now().timestamp_millis()) {
                    this.approval_tick_seq = 0;
                    return false;
                }
                cx.notify();
                true
            }) else {
                return;
            };
        })
        .detach();
    }
}
