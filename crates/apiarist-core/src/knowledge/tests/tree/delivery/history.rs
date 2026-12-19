use super::*;
#[tokio::test]
async fn compact_and_followup_exclude_revoked_observations_and_old_tool_blocks() {
    let f = Case::new();
    let p = f.proven(&f.root, "先前观察", "old");
    let old = card(&p).to_owned();
    f.adopt(p);
    f.adopt(proposal(&f.root, "目标保留", Kind::Goal));
    let api = f.publications();
    api.publish("first", &api.prepare().unwrap()).unwrap();
    let mut sink = Sink::open(&f, None).await;
    let sid = &sink.sid.clone();
    let store = &f.store;
    store.replace_with_summary(sid, "无来源摘要").unwrap();
    store.add_message(sid, "user", "无关旧问题", None).unwrap();
    sink.bind(grant(&f, &f.root));
    sink.send().await.unwrap();
    let first = sink.received().to_string();
    assert!(first.contains("先前观察"));
    assert!(!first.contains("无来源摘要"));
    store
        .add_message_full(
            sid,
            "assistant",
            "旧回复",
            None,
            None,
            Some(&json!({"toolCalls":[{"id":"old-call","name":"read_file","arguments":"{}"}]})),
        )
        .unwrap();
    store
        .add_message_full(
            sid,
            "tool",
            "旧工具结果",
            None,
            None,
            Some(&json!({"toolCallId":"old-call","name":"read_file"})),
        )
        .unwrap();
    decide_verdict(store, &old, "unverified", None, None, None).unwrap();
    let (_, mut rx) = watch::channel(false);
    let session = store.get_session(sid).unwrap().unwrap();
    let note = crate::endpoint::run_compact(&sink.rt, &session, &mut rx, None)
        .await
        .unwrap();
    assert!(note.contains("隔离"));
    assert!(sink.rx.try_recv().is_err());
    assert!(store
        .list_messages(sid, None)
        .unwrap()
        .iter()
        .any(|r| r.content == "无关旧问题"));
    for bound in [true, false] {
        if !bound {
            sink.bind(Value::Null);
        }
        sink.send().await.unwrap();
        let req = sink.received().to_string();
        for hidden in [
            "旧回复",
            "old-call",
            "旧工具结果",
            "先前观察",
            "无来源摘要",
            "无关旧问题",
        ] {
            assert!(!req.contains(hidden));
        }
        assert_eq!(req.contains("目标保留"), bound);
    }
}

#[tokio::test]
async fn unchanged_followup_keeps_one_exchange_but_revocation_rebuilds_without_it() {
    let f = Case::new();
    let p = f.proven(&f.root, "旧观察", "asset");
    let old = card(&p).to_owned();
    f.adopt(p);
    let api = f.publications();
    api.publish("p", &api.prepare().unwrap()).unwrap();
    let mut sink = Sink::open(&f, None).await;
    sink.bind(grant(&f, &f.root));
    sink.send().await.unwrap();
    assert!(sink.received().to_string().contains("旧观察"));
    sink.send().await.unwrap();
    let same = sink.received();
    assert!(same["messages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["role"] == "assistant" && m["content"] == "ok"));
    decide_verdict(&f.store, &old, "unverified", None, None, None).unwrap();
    sink.send().await.unwrap();
    let next = sink.received();
    assert!(!next.to_string().contains("旧观察"));
    assert!(!next["messages"]
        .as_array()
        .unwrap()
        .iter()
        .any(|m| m["role"] == "assistant"));
}
#[test]
fn v36_sessions_upgrade_without_implicit_scope_grants() {
    let f = Case::new();
    let path = f.store.path_for_test();
    f.store.conn().execute_batch("DROP TABLE kn_history_floor;DROP TABLE kn_worker_grants;DROP TABLE kn_scope_grants;DELETE FROM schema_version WHERE version>=37;INSERT OR IGNORE INTO schema_version VALUES(36,'old');DELETE FROM schema_migrations WHERE version>=37;").unwrap();
    drop(f.store);
    let store = Store::open(&path).unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        crate::state::SCHEMA_VERSION
    );
    assert!(!crate::knowledge::delivery::scope::protected(&store, "legacy").unwrap());
}
