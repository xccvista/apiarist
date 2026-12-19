use super::*;
use crate::knowledge::reader::call;

#[test]
fn review_exposes_original_quote_and_drafts_without_promoting_them() {
    let f = Case::new();
    let sid = f.session();
    let change = |request| {
        call(
            &f.store,
            "knowledge/reader/change",
            &json!({"projectId":"default","specId":f.spec,"request":request}),
        )
        .unwrap()
    };
    let target = f.target();
    change(json!({"action":"watch","baseline":1,"session":sid,"target":target}));
    for body in [
        "目标：是否支持？",
        "目标：不要导出",
        "已完成修复",
        "看看订单",
    ] {
        let id = f.store.add_message(&sid, "user", body, None).unwrap();
        intake::on_message(&f.store, &sid, id).unwrap();
    }
    let body = "目标：跨页";
    let id = f.store.add_message(&sid, "user", body, None).unwrap();
    let input = json!({"action":"intake","baseline":5,"selection":{"target":target,"source":{"type":"message","session":sid,"id":id},"hash":sha256_hex(body.as_bytes()),"truncated":false}});
    let receipt = change(input.clone());
    assert_eq!(receipt, change(input));
    let review = call(
        &f.store,
        "knowledge/reader/get",
        &json!({"projectId":"default","specId":f.spec,"request":{"action":"review"}}),
    )
    .unwrap();
    assert_eq!(review["page"]["watches"][&sid]["node"], f.root);
    let items = review["page"]["items"].as_array().unwrap();
    assert_eq!(items.len(), 5);
    let goal = items
        .iter()
        .find(|i| i["id"] == receipt["page"]["id"])
        .unwrap();
    assert_eq!(goal["origin"]["quote"], body);
    assert_eq!(goal["input"]["text"], "跨页");
    assert_eq!(
        items.iter().filter(|i| i["input"]["draft"] == true).count(),
        4
    );
    assert!(f.view().goals.is_empty());
}

#[test]
fn foreign_session_summary_and_removed_source_are_unavailable() {
    let f = Case::new();
    let sid = f.session();
    let foreign = f.store.create_project("同名", None).unwrap();
    let other = f
        .store
        .create_session("原话", None, None, None, Some(&foreign.id), "main")
        .unwrap();
    let err = f.take(f.message(&other.id, "目标：他处")).unwrap_err();
    assert!(err.to_string().contains("原话不可用"));
    let id = f.take(f.message(&sid, "目标：旧话")).unwrap().id;
    f.store.replace_with_summary(&sid, "目标：摘要").unwrap();
    let summary = f.store.list_messages(&sid, None).unwrap().pop().unwrap();
    let item = Selection {
        target: f.target(),
        source: Source::Message {
            session: sid,
            id: summary.id,
        },
        hash: sha256_hex(summary.content.as_bytes()),
        truncated: false,
    };
    assert!(f.take(item).unwrap_err().to_string().contains("原话不可用"));
    let err = f.send("removed", f.request(Change::Adopt(id))).unwrap_err();
    assert!(err.to_string().contains("原话不可用"));
    assert_eq!(f.view().candidates.len(), 1);
}

#[test]
fn upgrade_from_v37_has_no_active_watch() {
    let f = Case::new();
    let sid = f.session();
    let path = f.store.path_for_test();
    f.store.conn().execute_batch("DROP TABLE kn_intake; DROP TABLE kn_watch;
 DELETE FROM schema_version WHERE version>=38; INSERT OR IGNORE INTO schema_version VALUES(37,'old');
 DELETE FROM schema_migrations WHERE version>=38;").unwrap();
    drop(f.store);
    let store = Store::open(&path).unwrap();
    let id = store
        .add_message(&sid, "user", "目标：升级后", None)
        .unwrap();
    intake::on_message(&store, &sid, id).unwrap();
    assert_eq!(
        store.schema_version().unwrap(),
        crate::state::SCHEMA_VERSION
    );
    let tree = preview(&store, "default", &f.spec).unwrap();
    assert_eq!(tree.nodes.len(), 1);
    assert!(tree.candidates.is_empty());
}
