//! assets 测试：approval。

use super::super::*;
use super::common::*;
use crate::state::InboxItemInput;

#[test]
fn request_delete_waits_for_approval_then_executes() {
    let (_root, store, ws) = setup();
    let file = ws.join("doomed.txt");
    write(&file, "keep me");
    let a = register(
        &store,
        "default",
        None,
        file.to_str().unwrap(),
        None,
        None,
        false,
    )
    .unwrap();

    let item = request_delete(&store, &a.id).unwrap();
    assert_eq!(item.kind, "risk");
    assert_eq!(item.state, "pending");
    assert_eq!(item.payload["action"], "asset.delete");
    assert!(file.exists(), "申请阶段不得动文件");
    assert_eq!(store.get_asset(&a.id).unwrap().unwrap().state, "scratch");
    assert_eq!(store.inbox_pending_count(Some("default")).unwrap(), 1);

    // 幂等：重复申请返回同一待决条目。
    let again = request_delete(&store, &a.id).unwrap();
    assert_eq!(again.id, item.id);
    assert_eq!(store.inbox_pending_count(Some("default")).unwrap(), 1);

    assert!(store
        .decide_inbox_item(&item.id, "approved", "tester")
        .unwrap());
    let decided = store.get_inbox_item(&item.id).unwrap().unwrap();
    let deleted = apply_approval(&store, &decided).unwrap().unwrap();
    assert_eq!(deleted.state, "deleted");
    assert!(!file.exists(), "批准后文件应移入回收区");
    assert_eq!(store.inbox_pending_count(Some("default")).unwrap(), 0);
}

#[test]
fn batch_decide_only_touches_pending_items() {
    let (_root, store, _ws) = setup();
    let a = store
        .create_inbox_item(InboxItemInput {
            project_id: "default",
            session_id: None,
            kind: "risk",
            title: "甲",
            reason: None,
            risk: "high",
            payload: None,
            source: None,
        })
        .unwrap();
    let b = store
        .create_inbox_item(InboxItemInput {
            project_id: "default",
            session_id: None,
            kind: "notice",
            title: "乙",
            reason: None,
            risk: "low",
            payload: None,
            source: None,
        })
        .unwrap();
    let ids = vec![a.id.clone(), b.id.clone()];
    assert_eq!(
        store
            .decide_inbox_items(&ids, "approved", "tester")
            .unwrap(),
        2
    );
    assert_eq!(store.inbox_pending_count(Some("default")).unwrap(), 0);
    // 再裁一次：已非 pending，计数为 0，不报错。
    assert_eq!(
        store
            .decide_inbox_items(&ids, "rejected", "tester")
            .unwrap(),
        0
    );
}
