//! 会话流卡片的中文档位测试（#50②）。

#![cfg(test)]

#[cfg(test)]
mod card_label_tests {
    use crate::ui::app::message_card_simple::approval_status_label;

    #[test]
    fn approved_states_are_distinct() {
        assert_eq!(approval_status_label("pending"), "等待确认");
        assert_eq!(approval_status_label("once"), "已允许一次");
        assert_eq!(approval_status_label("session"), "本会话已允许");
    }

    #[test]
    fn cancelled_is_not_denied() {
        assert_eq!(
            approval_status_label("cancelled"),
            "已取消",
            "取消应显示为已取消"
        );
        assert_eq!(
            approval_status_label("timeout"),
            "超时 · 按拒绝处理",
            "超时按拒绝处理但不显示为已拒绝"
        );
        assert_ne!(
            approval_status_label("cancelled"),
            approval_status_label("deny"),
            "取消与拒绝是两回事，用户不能被告知是自己拒的"
        );
    }

    /// 内核只写这五个档位，其余一律按已拒绝显示，不留空白
    #[test]
    fn unknown_state_falls_back_to_denied() {
        assert_eq!(
            approval_status_label("whatever"),
            "已拒绝",
            "未知状态应回落为已拒绝"
        );
        assert_eq!(approval_status_label(""), "已拒绝", "空状态应回落为已拒绝");
    }
}
