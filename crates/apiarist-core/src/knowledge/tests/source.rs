//! 源文档 API 边界测试：项目隔离 / 空源拒绝 / 保存走写意图且不留半成品。

use super::super::*;
use super::setup;
use crate::state::WriteIntentClaim;

#[test]
fn project_isolation_and_empty_sources_rejected() {
    let (_dir, store, spec) = setup();
    let other = store.create_project("另一个项目", None).unwrap();
    // 需求不属于该项目 → 拒绝创建源文档。
    assert!(create_source(&store, &other.id, &spec, "a.md", None, "x").is_err());
    // 无源文档 → 拒绝锁定。
    assert!(lock(&store, "default", &spec, "tester", None, false).is_err());
}

#[test]
fn source_save_goes_through_write_intent_and_leaves_no_partial() {
    let (_dir, store, spec) = setup();
    let src = create_source(&store, "default", &spec, "a.md", None, "v1").unwrap();
    let path = source_intent_path(&src);

    // 其他会话持有写意图 → 本次保存被拒绝，工作副本不变。
    let held = store
        .claim_write_intent("other", &path, Some(&src.content_hash), None)
        .unwrap();
    let held_id = match held {
        WriteIntentClaim::Granted(row) => row.id,
        WriteIntentClaim::Conflict { .. } => panic!("首个申请不应冲突"),
    };
    let err = save_source(&store, &src.id, "v2", "view").unwrap_err();
    assert!(err.to_string().contains("写意图冲突"), "实际错误：{err}");
    assert_eq!(store.get_kn_source(&src.id).unwrap().unwrap().body, "v1");
    assert_eq!(
        store
            .list_write_intents(Some(&path), Some("pending"), 10)
            .unwrap()
            .len(),
        1,
        "冲突只保留持有者，不额外残留半成品意图"
    );

    // 释放后可保存；意图提交，审计留痕。
    store.abort_write_intent(&held_id).unwrap();
    let saved = save_source(&store, &src.id, "v2", "view").unwrap();
    assert_eq!(saved.body, "v2");
    assert!(saved.dirty);
    assert!(
        store
            .list_write_intents(Some(&path), Some("pending"), 10)
            .unwrap()
            .is_empty(),
        "成功后不得残留 pending 意图"
    );
    let events = store
        .list_audit_events(&crate::state::AuditFilter {
            session_id: None,
            action: Some("knowledge.source.write_intent"),
            query: None,
            limit: 10,
            offset: 0,
        })
        .unwrap();
    assert!(events
        .iter()
        .any(|e| e.action == "knowledge.source.write_intent"));
    // 保存不触发派生：快照仍不存在。
    assert!(store.get_kn_snapshot("any").unwrap().is_none());
}
