//! 审批测试。

use super::*;
use serde_json::json;

use crate::state::{InboxItemInput, ScheduleInput, Store};

pub(crate) fn setup() -> (crate::testkit::TempDir, Store) {
    let root = crate::testkit::temp_dir("approval-test");
    let store = Store::open(&root.join("apiarist.db")).unwrap();
    store.ensure_default_project().unwrap();
    (root, store)
}

#[tokio::test]
pub(crate) async fn project_archive_waits_for_approval_and_runs_once() {
    let (_root, store) = setup();
    let project = store.create_project("待归档", None).unwrap();

    let item = request_project_archive(&store, &project.id).unwrap();
    assert_eq!(item.kind, "risk");
    assert_eq!(item.state, "pending");
    assert_eq!(item.payload["action"], "project.archive");
    assert_eq!(
        store.get_project(&project.id).unwrap().unwrap().status,
        "active",
        "申请阶段不得改项目状态"
    );
    assert_eq!(store.inbox_pending_count(Some(&project.id)).unwrap(), 1);

    // 幂等：重复申请复用同一待决条目。
    let again = request_project_archive(&store, &project.id).unwrap();
    assert_eq!(again.id, item.id);
    assert_eq!(store.inbox_pending_count(Some(&project.id)).unwrap(), 1);

    // 拒绝无副作用。
    let rejected = decide(&store, &item.id, "rejected", "tester")
        .await
        .unwrap();
    assert!(rejected.ok);
    assert!(rejected.effect.is_null());
    assert_eq!(
        store.get_project(&project.id).unwrap().unwrap().status,
        "active"
    );

    // 再申请后批准：只执行一次。
    let item2 = request_project_archive(&store, &project.id).unwrap();
    assert_ne!(item2.id, item.id, "拒绝后应允许重新申请");
    let outcome = decide(&store, &item2.id, "approved", "tester")
        .await
        .unwrap();
    assert!(outcome.ok);
    assert_eq!(outcome.effect["action"], "project.archive");
    assert_eq!(outcome.effect["ok"], true);
    assert_eq!(
        store.get_project(&project.id).unwrap().unwrap().status,
        "archived"
    );

    // 第二次裁定不再执行。
    let twice = decide(&store, &item2.id, "approved", "tester")
        .await
        .unwrap();
    assert!(!twice.ok);
    assert!(twice.effect.is_null());
}

#[tokio::test]
pub(crate) async fn approval_precheck_failure_keeps_item_pending() {
    let (_root, store) = setup();
    let project = store.create_project("忙", None).unwrap();
    let session = store
        .create_session("live", None, None, None, Some(&project.id), "main")
        .unwrap();
    let item = request_project_archive(&store, &project.id).unwrap();

    let err = decide(&store, &item.id, "approved", "tester")
        .await
        .unwrap_err();
    assert!(err.to_string().contains("未结束会话"));
    assert_eq!(
        store.get_inbox_item(&item.id).unwrap().unwrap().state,
        "pending",
        "前置校验失败必须保留 pending"
    );
    assert_eq!(
        store.get_project(&project.id).unwrap().unwrap().status,
        "active"
    );

    // 会话结束后可正常批准。
    store.close_session(&session.id).unwrap();
    let outcome = decide(&store, &item.id, "approved", "tester")
        .await
        .unwrap();
    assert!(outcome.ok);
    assert_eq!(outcome.effect["ok"], true);
}

#[tokio::test]
pub(crate) async fn schedule_delete_and_disable_are_gated() {
    let (_root, store) = setup();
    let project = store.create_project("定时项目", None).unwrap();
    let row = store
        .create_schedule(ScheduleInput {
            project_id: &project.id,
            pack_id: "pack",
            flow: "flow",
            name: "每日",
            cron: "0 9 * * *",
            output: None,
            next_run_at: None,
            notify_session: None,
        })
        .unwrap();

    // 停用：申请阶段仍启用。
    let disable = request_schedule_disable(&store, &row.id).unwrap();
    assert_eq!(disable.payload["action"], "schedule.disable");
    assert!(store.get_schedule(&row.id).unwrap().unwrap().enabled);
    let outcome = decide(&store, &disable.id, "approved", "tester")
        .await
        .unwrap();
    assert_eq!(outcome.effect["action"], "schedule.disable");
    assert!(!store.get_schedule(&row.id).unwrap().unwrap().enabled);

    // 删除：申请阶段定时仍在。
    let delete = request_schedule_delete(&store, &row.id).unwrap();
    assert_eq!(delete.payload["action"], "schedule.delete");
    assert!(store.get_schedule(&row.id).unwrap().is_some());
    let outcome = decide(&store, &delete.id, "approved", "tester")
        .await
        .unwrap();
    assert_eq!(outcome.effect["ok"], true);
    assert!(store.get_schedule(&row.id).unwrap().is_none());
}

#[tokio::test]
pub(crate) async fn cross_project_target_is_rejected_and_batch_reports_each_item() {
    let (_root, store) = setup();
    let a = store.create_project("甲", None).unwrap();
    let b = store.create_project("乙", None).unwrap();

    // 条目属于甲，payload 指向乙：申请可登记，但批准被拒绝且保留 pending。
    let item = store
        .create_inbox_item(InboxItemInput {
            project_id: &a.id,
            session_id: None,
            kind: "risk",
            title: "跨项目",
            reason: None,
            risk: "high",
            payload: Some(&json!({
                "action": "project.archive",
                "projectId": b.id,
            })),
            source: Some("project.archive"),
        })
        .unwrap();
    let err = decide(&store, &item.id, "approved", "tester")
        .await
        .unwrap_err();
    assert!(err.to_string().contains("跨项目"));
    assert_eq!(
        store.get_inbox_item(&item.id).unwrap().unwrap().state,
        "pending"
    );

    // 批量：一项成功、一项失败，逐项回显且不中断。
    let ok_item = request_project_archive(&store, &a.id).unwrap();
    let outcomes = decide_batch(
        &store,
        &[ok_item.id.clone(), item.id.clone()],
        "approved",
        "tester",
    )
    .await
    .unwrap();
    assert_eq!(outcomes.len(), 2);
    assert!(outcomes[0].ok);
    assert!(!outcomes[1].ok);
    assert!(outcomes[1]
        .error
        .as_deref()
        .unwrap_or("")
        .contains("跨项目"));
    assert_eq!(
        store.get_inbox_item(&item.id).unwrap().unwrap().state,
        "pending",
        "失败项保留 pending"
    );
}
