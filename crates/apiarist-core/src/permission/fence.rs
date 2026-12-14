//! 轮次围栏（C3，mcode 吸收规格 §6）：审批回调到达时的相位校验。
//!
//! 机制精华（mcode `openToolResultTail` 语义）：审批回调到达时校验轮次相位
//! 与租约同一性，失效轮次直接 block（「Tool-result delivery seam is closed」），
//! 不得把裁定投进已关闭的投递缝。
//!
//! apiarist 现状：`Broker::reply` 只按 requestId 从 pending 移除，不校验回调到达
//! 时轮次是否还在——过期回调只能靠「权限请求不存在或已结束」兜底，而 pending
//! 在轮次取消/超时后可能仍残留（oneshot sender 未消费），此时 reply 会成功
//! 投进一个没人听的缝。本模块把相位校验固化为 `TurnHandle` 的活跃判定：
//!
//! - `ask` 发起时捕获 [`TurnHandle`]（进程级代际 + 活跃标记）；
//! - 轮次收尾 drop 句柄即置失效（幂等）；
//! - `reply` 到达先验 `is_active()`，失效即拒绝并给可诊断文案。

use super::types::TurnHandle;
use super::Decision;
use crate::logging::LogErr;
use crate::sync_ext::MutexExt;
use anyhow::{anyhow, Result};

impl TurnHandle {
    /// 发起一轮新审批时从 Broker 捕获句柄（代际 +1 并登记活跃）。
    pub(crate) fn begin(session_id: &str, broker: &super::Broker) -> Self {
        use std::sync::atomic::Ordering;
        let generation = broker.turn_generation.fetch_add(1, Ordering::AcqRel) + 1;
        let handle = TurnHandle::new(session_id.to_string(), generation);
        handle.mark_active();
        handle
    }
}

impl super::Broker {
    /// 相位校验（C3）：reply 投递前验回调所属轮次仍活跃。
    /// 失效轮次返回 Err（「投递缝已关闭」语义），调用方按错误回给客户端。
    pub(super) fn verify_turn_phase(
        &self,
        pending: &super::Pending,
        request_id: &str,
    ) -> Result<()> {
        if pending.turn.is_active() {
            return Ok(());
        }
        // 失效轮次：顺手清掉残留 pending，防止后续 reply 再撞一次。
        self.pending.lock_recover().remove(request_id);
        Err(anyhow!(
            "权限请求 {request_id} 的轮次已结束（投递缝已关闭），裁定不再受理"
        ))
    }

    /// 主动关闭某会话的轮次围栏（worker cancel 路径用）：把该会话所有
    /// pending 的句柄置失效。返回被关闭的 pending 数。
    pub fn close_session_turn(&self, session_id: &str) -> usize {
        let mut closed = 0;
        let mut pending = self.pending.lock_recover();
        for p in pending.values_mut() {
            if p.turn.session_id() == session_id && p.turn.is_active() {
                p.turn.close();
                closed += 1;
            }
        }
        closed
    }
}

/// reply 的统一入口语义（供 dispatch 层引用）：先验相位再投递。
pub(super) fn deliver_or_block(
    broker: &super::Broker,
    request_id: &str,
    decision: Decision,
) -> Result<()> {
    let p = broker
        .pending
        .lock_recover()
        .remove(request_id)
        .ok_or_else(|| anyhow!("权限请求不存在或已结束: {request_id}"))?;
    broker.verify_turn_phase(&p, request_id)?;
    let card = super::card_status_of(decision);
    if let Some(store) = &broker.store {
        store
            .resolve_permission_request(request_id, "resolved", Some(decision.as_str()))
            .ignore_with_log("审批单结果落库");
        super::PermissionRequest::resolve_card_by_request_id(request_id, store, card);
    }
    // 等待方可能已超时退出，无人接收属正常情形，刻意静默。
    let _ = p.tx.send(decision);
    broker.broadcast_notify(super::resolved_frame(request_id, "resolved", card));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::permission::{Broker, Pending};
    use tokio::sync::oneshot;

    fn broker_with_pending(id: &str, session: &str) -> (Broker, oneshot::Receiver<Decision>) {
        let broker = Broker::new();
        let (tx, rx) = oneshot::channel();
        let turn = TurnHandle::begin(session, &broker);
        broker.pending.lock_recover().insert(
            id.to_string(),
            Pending {
                tx,
                grant: None,
                turn,
            },
        );
        (broker, rx)
    }

    #[test]
    fn reply_delivers_while_turn_is_active() {
        let (broker, _rx) = broker_with_pending("req-1", "sess-1");
        deliver_or_block(&broker, "req-1", Decision::AllowOnce).expect("活跃轮次应受理");
    }

    #[test]
    fn reply_is_blocked_after_turn_closed() {
        let (broker, rx) = broker_with_pending("req-2", "sess-2");
        // 模拟轮次收尾：close 置失效（轮次 drop 句柄的同款效果）。
        broker
            .pending
            .lock_recover()
            .get("req-2")
            .unwrap()
            .turn
            .close();
        let err = deliver_or_block(&broker, "req-2", Decision::Deny)
            .expect_err("失效轮次的裁定必须被拒绝");
        assert!(
            err.to_string().contains("投递缝已关闭"),
            "拒绝文案要说明缝已关闭：{err}"
        );
        // pending 已被清掉，重复 reply 走「不存在或已结束」。
        let err2 =
            deliver_or_block(&broker, "req-2", Decision::Deny).expect_err("重复裁定应报不存在");
        assert!(err2.to_string().contains("不存在或已结束"));
        drop(rx);
    }

    #[test]
    fn close_session_turn_invalidates_all_pending_of_that_session() {
        let (broker, _rx) = broker_with_pending("req-a", "sess-x");
        broker_with_pending_into(&broker, "req-b", "sess-x");
        broker_with_pending_into(&broker, "req-c", "sess-y");
        let closed = broker.close_session_turn("sess-x");
        assert_eq!(closed, 2, "只关本会话的 pending");
        assert!(deliver_or_block(&broker, "req-a", Decision::Deny).is_err());
        // 别的会话不受影响。
        deliver_or_block(&broker, "req-c", Decision::Deny).expect("其它会话的轮次仍活跃");
    }

    fn broker_with_pending_into(broker: &Broker, id: &str, session: &str) {
        let (tx, _rx) = oneshot::channel();
        let turn = TurnHandle::begin(session, broker);
        broker.pending.lock_recover().insert(
            id.to_string(),
            Pending {
                tx,
                grant: None,
                turn,
            },
        );
    }
}
