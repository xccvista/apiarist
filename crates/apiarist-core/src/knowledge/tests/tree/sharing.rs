use super::*;
use crate::knowledge::reader::call;
use serde_json::Value;

fn other(f: &Case) -> String {
    let spec = f.store.create_spec("default", "另一份").unwrap().id;
    write(
        f,
        &spec,
        Change::Create {
            parent: None,
            title: "订单导出".into(),
            environment: "main".into(),
        },
    )
    .unwrap();
    spec
}
fn write(f: &Case, spec: &str, action: Change) -> anyhow::Result<Receipt> {
    let baseline = preview(&f.store, "default", spec)?.revision;
    change(
        &f.store,
        "default",
        spec,
        &uuid::Uuid::new_v4().to_string(),
        Request {
            baseline,
            actor: Actor::User,
            change: action,
        },
    )
}
fn follow(f: &Case, spec: &str, node: &str) -> anyhow::Result<Value> {
    call(
        &f.store,
        "knowledge/reader/get",
        &json!({"projectId":"default","specId":spec,"request":{"action":"follow","node":node}}),
    )
    .map(|v| v["page"].clone())
}
fn publish(f: &Case) -> String {
    let api = f.publications();
    api.publish("source", &api.prepare().unwrap()).unwrap().id
}
#[test]
fn independent_heads_and_revocable_reference_only_expose_one_live_node() {
    let f = Case::new();
    let node = f.node("范围");
    let p = f.proven(&node, "已测", "e");
    let evidence = card(&p).to_owned();
    let id = f.adopt(p);
    f.adopt(proposal(&f.root, "PRIVATE", Kind::Goal));
    let version = publish(&f);
    let spec = other(&f);
    let api = releases(&f.store, &spec);
    assert!(api.current(None).unwrap().is_none());
    let link = |enabled| Change::Reference {
        owner: f.spec.clone(),
        node: node.clone(),
        enabled,
    };
    write(&f, &spec, link(true)).unwrap();
    api.publish("receiver", &api.prepare().unwrap()).unwrap();
    let page = follow(&f, &spec, &node).unwrap();
    assert_eq!(page["stamp"]["version"], version);
    assert_eq!(page["catalog"]["sentences"][&id]["text"], "已测");
    assert!(!page.to_string().contains("PRIVATE"));
    assert!(api
        .current(None)
        .unwrap()
        .unwrap()
        .catalog
        .sentences
        .is_empty());
    let default = call(
        &f.store,
        "knowledge/reader/get",
        &json!({"projectId":"default","request":{"action":"current"}}),
    )
    .unwrap();
    assert_eq!(default["specId"], spec);
    assert!(write(&f, &spec, f.revise(&node, &f.root, "越权", "main"))
        .unwrap_err()
        .to_string()
        .contains("节点不存在"));
    decide_verdict(&f.store, &evidence, "unverified", None, None, None).unwrap();
    assert_eq!(
        follow(&f, &spec, &node).unwrap()["catalog"]["sentences"],
        json!({})
    );
    write(&f, &spec, link(false)).unwrap();
    assert!(follow(&f, &spec, &node)
        .unwrap_err()
        .to_string()
        .contains("只读引用不可用"));
}
#[test]
fn foreign_and_model_links_are_refused() {
    let f = Case::new();
    let foreign = f.store.create_project("另一个", None).unwrap();
    let owner = f.store.create_spec(&foreign.id, "同名").unwrap().id;
    let mut req = f.request(Change::Reference {
        owner,
        node: f.root.clone(),
        enabled: true,
    });
    assert!(f
        .send("cross", req.clone())
        .unwrap_err()
        .to_string()
        .contains("知识不可用"));
    req.actor = Actor::Model;
    assert!(f
        .send("model", req)
        .unwrap_err()
        .to_string()
        .contains("模型只能提案"));
    assert!(f.view().references.is_empty());
}
#[test]
fn split_then_merge_keeps_original_history_without_transferring_truth() {
    let f = Case::new();
    let old = f.node("旧");
    let left = f.node("甲");
    let right = f.node("乙");
    let end = f.node("合");
    let id = f.adopt(f.proven(&old, "原观察", "old"));
    let version = publish(&f);
    let spec = other(&f);
    write(
        &f,
        &spec,
        Change::Reference {
            owner: f.spec.clone(),
            node: old.clone(),
            enabled: true,
        },
    )
    .unwrap();
    let branches = vec![left.clone(), right.clone()];
    let req = f.request(Change::Reshape {
        from: vec![old.clone()],
        to: branches.clone(),
    });
    let receipt = f.send("split", req.clone()).unwrap();
    assert_eq!(f.send("split", req).unwrap(), receipt);
    assert_eq!(follow(&f, &spec, &old).unwrap()["choices"], json!(branches));
    let current = f.publications().current(None).unwrap().unwrap();
    assert!(!current.catalog.nodes.contains_key(&old));
    assert!(current.catalog.sentences.is_empty());
    let bad = f.request(Change::Reshape {
        from: branches.clone(),
        to: vec![old.clone()],
    });
    assert!(f
        .send("cycle", bad)
        .unwrap_err()
        .to_string()
        .contains("不在当前需求"));
    f.submit(Change::Reshape {
        from: branches,
        to: vec![end.clone()],
    });
    let routes = follow(&f, &spec, &old).unwrap();
    assert_eq!(routes["routes"][&left], json!([end]));
    assert_eq!(routes["routes"][&right], json!([end]));
    let path = f.store.path_for_test();
    drop(f.store);
    let store = Store::open(&path).unwrap();
    let tree = preview(&store, "default", &f.spec).unwrap();
    assert_eq!(tree.redirects[&old], vec![left.clone(), right.clone()]);
    for key in [left, right] {
        assert_eq!(tree.redirects[&key], vec![end.clone()]);
    }
    assert!(tree.facts.is_empty());
    let h = releases(&store, &f.spec).history(&version).unwrap();
    assert_eq!(h.then.sentences[&id].text, "原观察");
    assert!(!h.still_valid.contains(&id));
}
#[test]
fn upgrade_preserves_only_the_previously_published_head() {
    let f = Case::new();
    let id = publish(&f);
    let spec = other(&f);
    let path = f.store.path_for_test();
    f.store.conn().execute_batch("DROP TABLE kn_spec_heads; DELETE FROM schema_version WHERE version>=39;
 INSERT OR IGNORE INTO schema_version VALUES(38,'old');DELETE FROM schema_migrations WHERE version>=39;").unwrap();
    drop(f.store);
    let store = Store::open(&path).unwrap();
    assert_eq!(
        releases(&store, &f.spec)
            .current(None)
            .unwrap()
            .unwrap()
            .stamp
            .version,
        id
    );
    assert!(releases(&store, &spec).current(None).unwrap().is_none());
}
