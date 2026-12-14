//! 端点测试。

#![cfg(test)]

#[cfg(test)]
mod endpoint_tests {
    use super::super::frames::{domain_area_for_method, reply_is_success};

    #[test]
    fn domain_area_covers_mutations_only() {
        assert_eq!(domain_area_for_method("session/new"), Some("sessions"));
        assert_eq!(domain_area_for_method("project/archive"), Some("projects"));
        assert_eq!(domain_area_for_method("asset/purge"), Some("assets"));
        assert_eq!(
            domain_area_for_method("knowledge/spec/create"),
            Some("knowledge")
        );
        assert_eq!(domain_area_for_method("settings/update"), Some("settings"));
        assert_eq!(domain_area_for_method("worktree/merge"), Some("inbox"));
        assert_eq!(domain_area_for_method("session/list"), None);
        assert_eq!(domain_area_for_method("events/since"), None);
        assert_eq!(domain_area_for_method("permission/reply"), None);
    }

    #[test]
    fn reply_is_success_rejects_errors_and_garbage() {
        assert!(reply_is_success(r#"{"jsonrpc":"2.0","id":1,"result":{}}"#));
        assert!(!reply_is_success(
            r#"{"jsonrpc":"2.0","id":1,"error":{"code":-1}}"#
        ));
        assert!(!reply_is_success("not json"));
    }
}
