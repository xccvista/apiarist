//! 会话流 approval 卡就地结算的行为级测试（#48）。

#[cfg(test)]
mod tests {

    use crate::ui::approval_settle::settle_approval_card;
    use crate::ui::types::MessageItem;
    use serde_json::json;

    /// 造一张会话流里的 approval 卡（`status` 由入参决定）。
    fn card(request_id: &str, status: &str) -> MessageItem {
        let payload = json!({
            "requestId": request_id,
            "status": status,
            "summary": "写目录外文件",
            "scope": "/",
        });
        let content = payload.to_string();
        MessageItem {
            key: format!("db-{request_id}"),
            role: "assistant".into(),
            kind: Some("approval".into()),
            raw_content: content.clone(),
            content,
            reasoning: None,
            reasoning_open: false,
            tool_open: false,
            created_at: String::new(),
            payload: Some(payload),
        }
    }

    /// 读卡片 payload 的 status（payload 不在时返回空串）。
    fn status_of(m: &MessageItem) -> String {
        m.payload
            .as_ref()
            .and_then(|p| p.get("status"))
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string()
    }

    #[test]
    fn settle_rewrites_matching_card_only() {
        let mut msgs = vec![card("r-1", "pending"), card("r-2", "pending")];
        let n = settle_approval_card(&mut msgs, "r-1", "once");
        assert_eq!(n, 1, "只该改写命中的那一张");
        assert_eq!(status_of(&msgs[0]), "once");
        assert_eq!(status_of(&msgs[1]), "pending", "别的卡片不该被牵连");
    }

    #[test]
    fn decision_maps_to_card_status_vocabulary() {
        assert_eq!(
            crate::ui::approval_settle::approval_status_of_decision("allow_once"),
            "once"
        );
        assert_eq!(
            crate::ui::approval_settle::approval_status_of_decision("allow_session"),
            "session"
        );
        assert_eq!(
            crate::ui::approval_settle::approval_status_of_decision("deny"),
            "denied"
        );
        assert_eq!(
            crate::ui::approval_settle::approval_status_of_decision("garbage"),
            "denied"
        );
        assert_ne!(
            crate::ui::approval_settle::approval_status_of_decision("allow_once"),
            "pending"
        );
        assert_ne!(
            crate::ui::approval_settle::approval_status_of_decision("allow_session"),
            "pending"
        );
        assert_ne!(
            crate::ui::approval_settle::approval_status_of_decision("deny"),
            "pending"
        );
    }

    #[test]
    fn settle_leaves_other_kinds_and_missing_payload_alone() {
        let mut msgs = vec![
            card("r-9", "pending"),
            MessageItem {
                key: "other-kind".into(),
                role: "assistant".into(),
                kind: None,
                content: String::new(),
                raw_content: String::new(),
                reasoning: None,
                reasoning_open: false,
                tool_open: false,
                created_at: String::new(),
                payload: Some(json!({
                    "requestId": "r-9",
                    "status": "pending",
                })),
            },
            MessageItem {
                key: "missing-payload".into(),
                role: "assistant".into(),
                kind: Some("approval".into()),
                content: String::new(),
                raw_content: String::new(),
                reasoning: None,
                reasoning_open: false,
                tool_open: false,
                created_at: String::new(),
                payload: None,
            },
        ];
        let n = settle_approval_card(&mut msgs, "r-9", "denied");
        assert_eq!(n, 1, "只该改写 kind 为 approval 且 requestId 命中的那一张");
        assert_eq!(status_of(&msgs[0]), "denied");
        assert_eq!(status_of(&msgs[1]), "pending", "非 approval 卡片不该被牵连");
    }

    #[test]
    fn settle_skips_non_object_payload() {
        let mut msgs = vec![MessageItem {
            key: "bad-payload".into(),
            role: "assistant".into(),
            kind: Some("approval".into()),
            content: String::new(),
            raw_content: String::new(),
            reasoning: None,
            reasoning_open: false,
            tool_open: false,
            created_at: String::new(),
            payload: Some(json!("半截字符串")),
        }];
        let n = settle_approval_card(&mut msgs, "r-9", "denied");
        assert_eq!(n, 0, "payload 不是对象时不该改写");
        assert_eq!(
            msgs[0].payload.as_ref(),
            Some(&json!("半截字符串")),
            "非对象 payload 不许被改写成对象"
        );
    }

    #[test]
    fn settle_with_empty_request_id_is_noop() {
        let mut msgs = vec![card("", "pending"), card("r-0", "pending")];
        let n = settle_approval_card(&mut msgs, "", "denied");
        assert_eq!(n, 0, "空 requestId 不得误伤");
        assert_eq!(status_of(&msgs[0]), "pending");
        assert_eq!(status_of(&msgs[1]), "pending");
    }
}
