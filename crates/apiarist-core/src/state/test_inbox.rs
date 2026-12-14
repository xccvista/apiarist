//! 状态库测试：inbox（创建与项目隔离 / kind 与 risk 校验 / 裁定幂等与终态锁定 / 列表过滤）。
//!
//! 原为单条 93 行巨型用例（测试评审报告 T4 违规），现按「一用例一行为」拆分。

#![cfg(test)]

use crate::state::{InboxItemInput, *};

#[cfg(test)]
mod tests {
    use super::super::tests_common::*;
    use super::*;

    /// 临时库 + 默认项目，返回 `(目录守卫, store, 项目 id)`。
    fn fresh() -> (TempDir, Store, String) {
        let dir = temp_dir();
        let store = Store::open(&dir.join("apiarist.db")).unwrap();
        let project = store.ensure_default_project().unwrap();
        (dir, store, project.id)
    }

    /// 标准 pending 风险项（高险、带 payload）。
    fn risk_item(store: &Store, project_id: &str) -> InboxItemRow {
        store
            .create_inbox_item(InboxItemInput {
                project_id,
                session_id: None,
                kind: "risk",
                title: "批量删除 3 个文件",
                reason: Some("需确认后先入回收区"),
                risk: "high",
                payload: Some(&serde_json::json!({"paths": ["a", "b", "c"]})),
                source: Some("asset"),
            })
            .unwrap()
    }

    #[test]
    fn inbox_items_are_project_scoped() {
        let (_dir, store, project_id) = fresh();
        let other = store.create_project("另一个", None).unwrap();
        let item = risk_item(&store, &project_id);
        assert_eq!(item.state, "pending", "新条目应为待决");
        assert_eq!(item.payload["paths"].as_array().unwrap().len(), 3);
        assert_eq!(store.inbox_pending_count(Some(&project_id)).unwrap(), 1);
        assert_eq!(
            store.inbox_pending_count(Some(&other.id)).unwrap(),
            0,
            "其他项目的待决计数应为 0"
        );
        assert_eq!(
            store.inbox_pending_count(None).unwrap(),
            1,
            "不限项目时统计全部"
        );
    }

    #[test]
    fn inbox_rejects_unknown_kind_and_risk() {
        let (_dir, store, project_id) = fresh();
        assert!(
            store
                .create_inbox_item(InboxItemInput {
                    project_id: &project_id,
                    session_id: None,
                    kind: "bogus",
                    title: "x",
                    reason: None,
                    risk: "low",
                    payload: None,
                    source: None
                })
                .is_err(),
            "未知 kind 应被拒绝"
        );
        assert!(
            store
                .create_inbox_item(InboxItemInput {
                    project_id: &project_id,
                    session_id: None,
                    kind: "notice",
                    title: "x",
                    reason: None,
                    risk: "bogus",
                    payload: None,
                    source: None
                })
                .is_err(),
            "未知 risk 应被拒绝"
        );
    }

    #[test]
    fn only_pending_items_can_be_decided_once() {
        let (_dir, store, project_id) = fresh();
        let item = risk_item(&store, &project_id);
        assert!(
            store
                .decide_inbox_item(&item.id, "approved", "tester")
                .unwrap(),
            "首次裁定应生效"
        );
        assert!(
            !store
                .decide_inbox_item(&item.id, "rejected", "tester")
                .unwrap(),
            "终态条目不得再被裁定"
        );
        let after = store.get_inbox_item(&item.id).unwrap().unwrap();
        assert_eq!(after.state, "approved");
        assert_eq!(after.decided_by.as_deref(), Some("tester"));
        assert_eq!(store.inbox_pending_count(None).unwrap(), 0);
    }

    #[test]
    fn inbox_list_filters_by_project_and_kind() {
        let (_dir, store, project_id) = fresh();
        let other = store.create_project("另一个", None).unwrap();
        store
            .create_inbox_item(InboxItemInput {
                project_id: &project_id,
                session_id: None,
                kind: "notice",
                title: "容量触顶",
                reason: None,
                risk: "medium",
                payload: None,
                source: None,
            })
            .unwrap();
        store
            .create_inbox_item(InboxItemInput {
                project_id: &other.id,
                session_id: None,
                kind: "blocked",
                title: "跨会话写入",
                reason: None,
                risk: "high",
                payload: None,
                source: None,
            })
            .unwrap();

        let default_only = store
            .list_inbox_items(Some(&project_id), Some("pending"), None, 50)
            .unwrap();
        assert_eq!(default_only.len(), 1, "按项目过滤不应看到其他项目的条目");
        let notices = store
            .list_inbox_items(None, Some("pending"), Some("notice"), 50)
            .unwrap();
        assert_eq!(notices.len(), 1, "按 kind 过滤只应看到 notice");
    }
}
