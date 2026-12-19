use super::*;
use crate::chain::{add_requirement, project, tests::setup};
mod upgrade;
const MARK: &str = "chain/source/mark";
const DECIDE: &str = "chain/source/decide";
fn list(store: &Store) -> Value {
    call(store, "chain/source/list", &json!({"projectId":"default"})).unwrap()["items"].clone()
}
fn sample(store: &Store, kind: &str, role: &str) -> Value {
    let sid = store
        .create_session("样例", None, None, None, Some("default"), kind)
        .unwrap()
        .id;
    let text = "甲乙丙";
    let mid = store.add_message(&sid, role, text, None).unwrap();
    json!({"projectId":"default","key":"mark","request":{"sessionId":sid,"messageId":mid,"hash":sha256_hex(text.as_bytes()),"start":0,"end":6}})
}
fn decide(store: &Store, key: &str, receipt: &Value, action: Value) -> Result<Value> {
    call(
        store,
        DECIDE,
        &json!({"projectId":"default","key":key,"request":{"id":receipt["id"],"revision":receipt["revision"],"action":action}}),
    )
}
fn target(store: &Store, spec: &str, key: &str) -> Value {
    let req = add_requirement(store, spec, key, "原目标", None).unwrap();
    json!({"associate":{"requirementId":req.id,"specRevisionId":req.spec_rev_id}})
}
#[test]
fn only_identical_utf8_ranges_share_identity_after_restart() {
    let (store, dir) = setup();
    let mut mark = sample(&store, "main", "user");
    for (start, end) in [(-1, 6), (1, 6), (0, 4), (6, 3), (3, 3), (0, 10)] {
        let mut bad = mark.clone();
        bad["request"]["start"] = json!(start);
        bad["request"]["end"] = json!(end);
        assert!(call(&store, MARK, &bad)
            .unwrap_err()
            .to_string()
            .contains("片段范围"));
    }
    assert_eq!(list(&store), json!([]));
    let first = call(&store, MARK, &mark).unwrap();
    let ignored = decide(&store, "ignore", &first, json!("ignore")).unwrap();
    drop(store);
    let store = Store::open(&dir.join("apiarist.db")).unwrap();
    assert_eq!(call(&store, MARK, &mark).unwrap(), first);
    mark["key"] = json!("again");
    assert_eq!(call(&store, MARK, &mark).unwrap(), ignored);
    assert_eq!(list(&store)[0]["state"], "ignored");
    decide(&store, "restore", &ignored, json!("restore")).unwrap();
    mark["request"]["start"] = json!(3);
    mark["request"]["end"] = json!(9);
    assert!(call(&store, MARK, &mark)
        .unwrap_err()
        .to_string()
        .contains("其他请求"));
    mark["key"] = json!("overlap");
    assert_ne!(call(&store, MARK, &mark).unwrap()["id"], first["id"]);
    let rows = list(&store);
    assert_eq!(rows.as_array().unwrap().len(), 2);
    assert_eq!(rows[0]["state"], "pending");
    assert_eq!(rows[0]["quote"], "甲乙");
    assert_eq!(rows[1]["quote"], "乙丙");
}
#[test]
fn losing_source_access_hides_rows_and_blocks_receipts() {
    let (store, _dir) = setup();
    for (kind, role) in [("main", "assistant"), ("worker", "user")] {
        let bad = sample(&store, kind, role);
        assert!(call(&store, MARK, &bad)
            .unwrap_err()
            .to_string()
            .contains("原话不可用"));
    }
    let mark = sample(&store, "main", "user");
    let sid = mark["request"]["sessionId"].as_str().unwrap();
    let other = store.create_project("其他", None).unwrap();
    let mut bad = mark.clone();
    bad["projectId"] = json!(other.id);
    assert!(call(&store, MARK, &bad).is_err());
    let receipt = call(&store, MARK, &mark).unwrap();
    store.set_session_project(sid, &other.id).unwrap();
    assert_eq!(list(&store), json!([]));
    assert!(call(&store, MARK, &mark)
        .unwrap_err()
        .to_string()
        .contains("来源不可用"));
    assert!(decide(&store, "lost", &receipt, json!("ignore")).is_err());
    store.set_session_project(sid, "default").unwrap();
    assert_eq!(list(&store)[0]["id"], receipt["id"]);
    store.replace_with_summary(sid, "甲乙丙").unwrap();
    assert_eq!(list(&store), json!([]));
    assert!(call(&store, MARK, &mark).is_err());
}
#[test]
fn association_neither_adds_a_requirement_nor_advances_the_chain() {
    let (store, _dir) = setup();
    let spec = store.create_spec("default", "本地").unwrap().id;
    let other = store.create_project("外部", None).unwrap();
    let foreign = store.create_spec(&other.id, "本地").unwrap().id;
    let source = call(&store, MARK, &sample(&store, "main", "user")).unwrap();
    let action = target(&store, &spec, "R1");
    let before = json!(project(&store, &spec).unwrap());
    assert!(
        decide(&store, "other", &source, target(&store, &foreign, "R1"))
            .unwrap_err()
            .to_string()
            .contains("需求不可用")
    );
    let linked = decide(&store, "link", &source, action.clone()).unwrap();
    assert_eq!(
        decide(&store, "link", &source, action.clone()).unwrap(),
        linked
    );
    assert_eq!(list(&store)[0]["state"], "proposed");
    assert_eq!(
        list(&store)[0]["requirementId"],
        action["associate"]["requirementId"]
    );
    assert_eq!(before, json!(project(&store, &spec).unwrap()));
    store.create_spec_revision(&spec, None, "new").unwrap();
    let row = &list(&store)[0];
    assert_eq!(row["state"], "stale");
    assert!(row["requirementId"].is_null());
    let removed = decide(&store, "remove", &linked, json!("remove")).unwrap();
    assert!(decide(&store, "stale", &removed, action)
        .unwrap_err()
        .to_string()
        .contains("修订已变化"));
    assert_eq!(list(&store)[0]["state"], "pending");
}
#[test]
fn competing_targets_cannot_overwrite_the_winning_proposal() {
    let (store, _dir) = setup();
    let spec = store.create_spec("default", "并发").unwrap().id;
    let item = call(&store, MARK, &sample(&store, "main", "user")).unwrap();
    let a = target(&store, &spec, "A");
    let b = target(&store, &spec, "B");
    let barrier = std::sync::Barrier::new(2);
    let race = |key: &str, action: Value| {
        barrier.wait();
        decide(&store, key, &item, action)
    };
    let (left, right) = std::thread::scope(|s| {
        let x = s.spawn(|| race("a", a.clone()));
        let y = race("b", b.clone());
        (x.join().unwrap(), y)
    });
    let (winner, err) = match (left, right) {
        (Ok(_), Err(e)) => (a, e),
        (Err(e), Ok(_)) => (b, e),
        other => panic!("应仅有一项成功 {other:?}"),
    };
    assert!(err.to_string().contains("基线已变化"));
    let rows = list(&store);
    assert_eq!(rows[0]["revision"], 2);
    assert_eq!(
        rows[0]["requirementId"],
        winner["associate"]["requirementId"]
    );
}

#[test]
fn modified_message_masks_quotes_and_rejects_an_old_decision() {
    let (store, _dir) = setup();
    let mark = sample(&store, "main", "user");
    let receipt = call(&store, MARK, &mark).unwrap();
    let mut wrong = mark.clone();
    wrong["key"] = json!("wrong");
    wrong["request"]["hash"] = json!(sha256_hex("甲乙丁".as_bytes()));
    assert!(call(&store, MARK, &wrong)
        .unwrap_err()
        .to_string()
        .contains("来源修订"));
    let id = mark["request"]["messageId"].as_i64().unwrap();
    store
        .conn()
        .execute("UPDATE messages SET content='甲乙丁' WHERE id=?1", [id])
        .unwrap();
    assert_eq!(list(&store), json!([]), "片段相同也必须重验整条消息");
    assert!(decide(&store, "ignore", &receipt, json!("ignore"))
        .unwrap_err()
        .to_string()
        .contains("来源不可用"));
    assert!(call(&store, MARK, &mark).is_err());
}
#[test]
fn archived_project_disallows_listing_and_reusing_a_mark() {
    let (store, _dir) = setup();
    let other = store.create_project("样例", None).unwrap();
    let mut mark = sample(&store, "main", "user");
    let sid = mark["request"]["sessionId"].as_str().unwrap();
    store.set_session_project(sid, &other.id).unwrap();
    store.close_session(sid).unwrap();
    mark["projectId"] = json!(other.id);
    call(&store, MARK, &mark).unwrap();
    store.archive_project(&other.id).unwrap();
    for (method, params) in [
        (MARK, mark),
        ("chain/source/list", json!({"projectId":other.id})),
    ] {
        assert!(call(&store, method, &params)
            .unwrap_err()
            .to_string()
            .contains("项目不可用"));
    }
}
