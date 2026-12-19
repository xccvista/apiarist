//! 未归类来源与已有问题提案的边界。只使用现有知识接口和隔离 Store。
use super::*;
use crate::knowledge::reader::call;

fn watch(f: &Case, sid: &str, enabled: bool) {
    intake::watch(
        &f.store,
        "default",
        &f.spec,
        f.view().revision,
        sid,
        enabled.then(|| f.target()).as_ref(),
    )
    .unwrap();
}
fn message_id(item: &Selection) -> i64 {
    match item.source {
        Source::Message { id, .. } => id,
        _ => panic!("夹具应提供用户原话"),
    }
}

#[test]
fn unbound_message_needs_an_explicit_valid_target_for_manual_intake() {
    let f = Case::new();
    let sid = f.session();
    let item = f.message(&sid, "目标：保留订单");
    let rev = f.view().revision;
    intake::on_message(&f.store, &sid, message_id(&item)).unwrap();
    let mut params = json!({"projectId":"default","specId":f.spec,"request":{"action":"intake","baseline":rev,"selection":{"source":item.source,"hash":item.hash,"truncated":false}}});
    let submit = |v: &serde_json::Value| call(&f.store, "knowledge/reader/change", v);
    assert!(submit(&params)
        .unwrap_err()
        .to_string()
        .contains("知识请求参数无效"));
    params["request"]["selection"]["target"] =
        json!({"node":"missing","aspect":"范围","limits":""});
    assert!(submit(&params)
        .unwrap_err()
        .to_string()
        .contains("问题不存在"));
    assert_eq!(f.view().revision, rev);
    assert!(f.view().candidates.is_empty());

    params["request"]["selection"]["target"] = json!(item.target);
    let receipt = submit(&params).unwrap();
    let tree = f.view();
    assert_eq!(tree.candidates.len(), 1);
    assert_eq!(
        tree.candidates[receipt["page"]["id"].as_str().unwrap()].decision,
        Decision::Pending
    );
    assert!(tree.goals.is_empty());
}

#[test]
fn stopped_watch_keeps_the_candidate_but_replay_checks_the_source() {
    let f = Case::new();
    let sid = f.session();
    watch(&f, &sid, true);
    let mut item = f.message(&sid, "目标：导入");
    intake::on_message(&f.store, &sid, message_id(&item)).unwrap();
    let before = f.view();
    let id = before.candidates.keys().next().unwrap();
    watch(&f, &sid, false);
    item.hash = sha256_hex("目标：导出".as_bytes());
    assert!(f
        .take(item)
        .unwrap_err()
        .to_string()
        .contains("来源修订不符"));
    let after = f.view();
    assert_eq!(after.revision, before.revision);
    assert_eq!(after.candidates[id].input.text, "导入");
    assert_eq!(after.candidates[id].decision, Decision::Pending);
}

#[test]
fn restoring_a_bound_question_never_converts_it_to_a_goal() {
    let f = Case::new();
    let sid = f.session();
    watch(&f, &sid, true);
    let item = f.message(&sid, "目标：需要导出吗？");
    intake::on_message(&f.store, &sid, message_id(&item)).unwrap();
    let id = f.view().candidates.keys().next().unwrap().clone();
    f.submit(Change::Ignore(id.clone()));
    f.submit(Change::Restore(id.clone()));
    let err = f
        .send("draft", f.request(Change::Adopt(id.clone())))
        .unwrap_err();
    assert!(err.to_string().contains("完整待审"));
    let tree = f.view();
    let candidate = &tree.candidates[&id];
    assert!(candidate.input.draft);
    assert_eq!(candidate.input.node, f.root);
    assert_eq!(candidate.input.kind, Kind::Question);
    assert_eq!(json!(candidate.origin)["quote"], "目标：需要导出吗？");
    assert_eq!(candidate.decision, Decision::Pending);
    assert!(tree.goals.is_empty());
}

#[test]
fn identical_text_in_distinct_sessions_has_distinct_origins() {
    let f = Case::new();
    let first = f.session();
    let second = f.session();
    let a = f.take(f.message(&first, "目标：交付")).unwrap();
    let b = f.take(f.message(&second, "目标：交付")).unwrap();
    assert_ne!(a.id, b.id);
    let tree = f.view();
    assert_eq!(tree.candidates.len(), 2);
    for (id, sid) in [(a.id, first), (b.id, second)] {
        assert_eq!(json!(tree.candidates[&id].origin)["source"]["session"], sid);
    }
}

#[test]
fn manual_knowledge_receipts_are_scoped_to_the_selected_spec() {
    let f = Case::new();
    let other = f.store.create_spec("default", "另一份").unwrap().id;
    let root = change(
        &f.store,
        "default",
        &other,
        "other-root",
        Request {
            baseline: 0,
            actor: Actor::User,
            change: Change::Create {
                parent: None,
                title: "订单导出".into(),
                environment: "main".into(),
            },
        },
    )
    .unwrap();
    let item = f.message(&f.session(), "目标：分页");
    let copy = Selection {
        source: item.source.clone(),
        hash: item.hash.clone(),
        truncated: false,
        target: Target {
            node: root.id,
            ..f.target()
        },
    };
    let a = f.take(item).unwrap();
    let b = intake::submit(&f.store, "default", &other, root.revision, copy).unwrap();
    assert_ne!(a.id, b.id);
    let other_tree = preview(&f.store, "default", &other).unwrap();
    assert_eq!(other_tree.candidates.len(), 1);
    assert_eq!(f.view().candidates.len(), 1);
    assert_eq!(
        json!(f.view().candidates[&a.id].origin)["source"],
        json!(other_tree.candidates[&b.id].origin)["source"]
    );
}

#[test]
fn node_revision_change_blocks_both_automatic_intake_and_old_adoption() {
    let f = Case::new();
    let sid = f.session();
    watch(&f, &sid, true);
    let old = f.take(f.message(&sid, "目标：第一项")).unwrap();
    f.submit(Change::Revise {
        node: f.root.clone(),
        parent: None,
        title: "新范围".into(),
        environment: "main".into(),
    });
    let rev = f.view().revision;
    let item = f.message(&sid, "目标：第二项");
    let err = intake::on_message(&f.store, &sid, message_id(&item)).unwrap_err();
    assert!(err.to_string().contains("基线已变化"));
    let err = f.send("old", f.request(Change::Adopt(old.id))).unwrap_err();
    assert!(err.to_string().contains("节点已变更"));
    let tree = f.view();
    assert_eq!(tree.revision, rev);
    assert_eq!(tree.candidates.len(), 1);
    assert!(tree.goals.is_empty());
}
