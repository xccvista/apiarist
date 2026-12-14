//! 权限通知总线单测：`permission/resolved` 帧的形状与广播到达性（#139）。
//!
//! 这里只覆盖不依赖 store 的路径：`Broker::new()` 是纯内存构造，`reply` 会跳过落库，
//! 但**必须**照常广播——否则多开窗口就会留下永久僵尸卡。

use super::*;
use crate::sync_ext::MutexExt;

/// 造一条「等待裁定」的请求：同模块可见私有字段，直接塞进 `pending`，
/// 返回裁定投递的接收端（不消费它也能让 `reply` 成功）。
pub(crate) fn insert_pending(
    broker: &Broker,
    id: &str,
) -> tokio::sync::oneshot::Receiver<Decision> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    // C3：夹具也要带轮次句柄——否则 reply 的相位校验会把测试全挡在门外。
    let turn = super::TurnHandle::begin("test-session", broker);
    broker.pending.lock_recover().insert(
        id.to_string(),
        Pending {
            tx,
            grant: None,
            turn,
        },
    );
    rx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_frame_is_a_jsonrpc_notification() {
        let frame = resolved_frame("req-1", "timeout", "timeout");
        let v: serde_json::Value = serde_json::from_str(&frame).expect("通知帧必须是合法 JSON");
        assert_eq!(
            v["jsonrpc"],
            serde_json::json!("2.0"),
            "必须带 jsonrpc 版本"
        );
        assert_eq!(v["method"], serde_json::json!("permission/resolved"));
        assert!(v.get("id").is_none(), "通知帧不能带 id");
        assert_eq!(v["params"]["requestId"], serde_json::json!("req-1"));
        assert_eq!(v["params"]["reason"], serde_json::json!("timeout"));
    }

    #[test]
    fn reply_broadcasts_resolved_to_every_subscriber() {
        let broker = Broker::new();
        let mut rx_a = broker.subscribe();
        let mut rx_b = broker.subscribe();
        let _decision_rx = insert_pending(&broker, "req-9");
        broker
            .reply("req-9", Decision::AllowOnce)
            .expect("裁定应成功");

        let frame_a = rx_a.try_recv().expect("订阅端 A 应收到广播帧");
        let v_a: serde_json::Value =
            serde_json::from_str(&frame_a).expect("订阅端 A 的广播帧必须是合法 JSON");
        assert_eq!(
            v_a["method"],
            serde_json::json!("permission/resolved"),
            "订阅端 A 应收到 permission/resolved 通知"
        );
        assert_eq!(
            v_a["params"]["requestId"],
            serde_json::json!("req-9"),
            "订阅端 A 的 requestId 应匹配"
        );
        assert_eq!(
            v_a["params"]["reason"],
            serde_json::json!("resolved"),
            "订阅端 A 的 reason 应为 resolved"
        );

        let frame_b = rx_b.try_recv().expect("订阅端 B 应收到广播帧");
        let v_b: serde_json::Value =
            serde_json::from_str(&frame_b).expect("订阅端 B 的广播帧必须是合法 JSON");
        assert_eq!(
            v_b["method"],
            serde_json::json!("permission/resolved"),
            "订阅端 B 应收到 permission/resolved 通知"
        );
        assert_eq!(
            v_b["params"]["requestId"],
            serde_json::json!("req-9"),
            "订阅端 B 的 requestId 应匹配"
        );
        assert_eq!(
            v_b["params"]["reason"],
            serde_json::json!("resolved"),
            "订阅端 B 的 reason 应为 resolved"
        );
    }

    #[test]
    fn resolved_frame_carries_card_status() {
        let frame = resolved_frame("req-9", "timeout", "timeout");
        let v: serde_json::Value = serde_json::from_str(&frame).unwrap();
        assert_eq!(
            v["method"], "permission/resolved",
            "帧方法必须是 permission/resolved"
        );
        assert_eq!(v["params"]["requestId"], "req-9", "帧必须带上 requestId");
        assert_eq!(
            v["params"]["reason"], "timeout",
            "超时帧的 reason 必须是 timeout"
        );
        assert_eq!(
            v["params"]["status"], "timeout",
            "超时帧必须带上 timeout 档位"
        );

        let frame2 = resolved_frame("req-9", "resolved", "once");
        let v2: serde_json::Value = serde_json::from_str(&frame2).unwrap();
        assert_eq!(
            v2["params"]["reason"], "resolved",
            "裁定后的帧 reason 必须是 resolved"
        );
        assert_eq!(
            v2["params"]["status"], "once",
            "裁定后的帧要带上该落哪一档，视图不必自己猜"
        );
    }

    #[test]
    fn unknown_request_reply_broadcasts_nothing() {
        let broker = Broker::new();
        let mut rx = broker.subscribe();
        assert!(
            broker.reply("ghost", Decision::Deny).is_err(),
            "未知 requestId 的 reply 必须报错"
        );
        assert!(
            matches!(
                rx.try_recv(),
                Err(tokio::sync::broadcast::error::TryRecvError::Empty)
            ),
            "失败的裁定不得广播"
        );
    }

    /// 没有客户端连着内核时通知没人收，不是失败：终态已落库。
    #[test]
    fn reply_is_ok_without_any_subscriber() {
        let broker = Broker::new();
        let _decision_rx = insert_pending(&broker, "req-solo");
        broker
            .reply("req-solo", Decision::Deny)
            .expect("没有已连窗口时裁定仍应成功");
    }
}
