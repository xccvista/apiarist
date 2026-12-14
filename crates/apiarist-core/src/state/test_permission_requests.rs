//! 状态库测试：permission 请求队列（第 2/2 片，自 test_permissions 拆出，纯搬移）。

#![cfg(test)]

#[cfg(test)]
mod tests {

    use super::super::tests_common::*;
    use crate::state::*;
    use serde_json::json;

    /// 现状断言：`list_permission_requests` 没有会话维度，跨会话 pending 一并返回
    /// （r3 §16.6 F3）。若日后加 `sessionId` 过滤，本测试需随之改为断言过滤生效。
    #[test]
    fn pending_requests_are_listed_across_sessions() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        for (id, sid) in [("r1", "s1"), ("r2", "s2")] {
            store
                .insert_permission_request(PermissionRequestInput {
                    id,
                    session_id: sid,
                    kind: "exec",
                    summary: "执行",
                    detail: "cmd",
                    scope: "exec",
                    grant_json: None,
                })
                .unwrap();
        }
        let pending = store.list_permission_requests(Some("pending")).unwrap();
        assert_eq!(pending.len(), 2, "两个会话的 pending 都应返回");
        let mut sids: Vec<String> = pending
            .iter()
            .map(|r| r["sessionId"].as_str().unwrap_or("").to_string())
            .collect();
        sids.sort();
        assert_eq!(sids, vec!["s1".to_string(), "s2".to_string()]);
        // 过期同样不区分会话：两条一起转 timeout。
        let mut expired = store.expire_pending_requests().unwrap();
        expired.sort();
        assert_eq!(expired, vec!["r1".to_string(), "r2".to_string()]);
    }

    /// 超时收尾只结束审批单本身：不写授权记忆，也不留任何「同一 scope 不得再问」的抑制，
    /// 因此代理可以在下一轮以新 requestId 重新发起同一请求。
    #[test]
    fn timeout_resolution_allows_requeue_without_grant() {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let seeded = PermissionRequestInput {
            id: "req-timeout",
            session_id: "s1",
            kind: "fs",
            summary: "读取目录外文件",
            detail: "/etc/hosts",
            scope: "/etc",
            grant_json: None,
        };
        store.insert_permission_request(seeded).unwrap();
        assert_eq!(
            store
                .resolve_permission_request("req-timeout", "timeout", None)
                .unwrap(),
            1
        );

        assert!(
            store
                .list_permission_grants(Some("s1"), true)
                .unwrap()
                .is_empty(),
            "超时无人应答不得留下授权记忆"
        );

        let again = PermissionRequestInput {
            id: "req-reask",
            session_id: "s1",
            kind: "fs",
            summary: "读取目录外文件",
            detail: "/etc/hosts",
            scope: "/etc",
            grant_json: None,
        };
        store.insert_permission_request(again).unwrap();
        let pending = store.list_permission_requests(Some("pending")).unwrap();
        assert_eq!(pending.len(), 1, "同一 scope 重新开单必须能被登记");
        assert_eq!(pending[0]["requestId"], json!("req-reask"));
        drop(store);
    }
}
