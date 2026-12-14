//! 会话未读徽标（#130）：文案纯函数的口径测试。
//!
//! 条数由内核算（游标 `last_read_at` 之后的助手侧消息），这里只锁视图口径：
//! 选中会话不亮、非正数不亮、超过 99 封顶。

#![cfg(test)]

#[cfg(test)]
mod session_unread_tests {
    use crate::ui::{parse_sessions, unread_badge};
    use serde_json::json;

    #[test]
    fn zero_and_negative_never_show_badge() {
        assert_eq!(unread_badge(0, false), None);
        // 内核脏值（理论上不该出现）也不能渲染出「-3 未读」。
        assert_eq!(unread_badge(-3, false), None);
    }

    #[test]
    fn active_session_never_shows_badge() {
        // 界面正摆在你眼前，再亮一个数字是说谎。
        assert_eq!(unread_badge(7, true), None);
    }

    #[test]
    fn badge_shows_exact_count() {
        assert_eq!(unread_badge(1, false).as_deref(), Some("1 未读"));
        assert_eq!(unread_badge(42, false).as_deref(), Some("42 未读"));
    }

    #[test]
    fn badge_caps_at_99() {
        assert_eq!(unread_badge(99, false).as_deref(), Some("99 未读"));
        assert_eq!(unread_badge(100, false).as_deref(), Some("99+ 未读"));
        assert_eq!(
            unread_badge(i64::MAX, false).as_deref(),
            Some("99+ 未读"),
            "极大值也不能把会话行撑爆"
        );
    }

    #[test]
    fn parse_reads_unread_count() {
        let item = json!({
            "id": "s1",
            "name": "会话一",
            "unread_count": 5
        });
        let got = parse_sessions(&json!({ "sessions": [ item ] }));
        assert_eq!(got[0].unread_count, 5, "正常数字应照收");
    }

    #[test]
    fn parse_defaults_missing_unread_to_zero() {
        let item = json!({
            "id": "s1",
            "name": "会话一"
        });
        let got = parse_sessions(&json!({ "sessions": [ item ] }));
        assert_eq!(got[0].unread_count, 0, "字段缺失应记 0");
    }

    #[test]
    fn parse_maps_dirty_unread_to_zero() {
        let string_item = json!({
            "id": "s1",
            "name": "会话一",
            "unread_count": "3"
        });
        let got = parse_sessions(&json!({ "sessions": [ string_item ] }));
        assert_eq!(got[0].unread_count, 0, "字符串脏值应记 0");

        let null_item = json!({
            "id": "s1",
            "name": "会话一",
            "unread_count": null
        });
        let got = parse_sessions(&json!({ "sessions": [ null_item ] }));
        assert_eq!(got[0].unread_count, 0, "null 脏值应记 0");

        let negative_item = json!({
            "id": "s1",
            "name": "会话一",
            "unread_count": -2
        });
        let got = parse_sessions(&json!({ "sessions": [ negative_item ] }));
        assert_eq!(got[0].unread_count, -2, "负数应原样透传");
        assert_eq!(unread_badge(-2, false), None, "负数脏值不应渲染徽标");
    }
}
