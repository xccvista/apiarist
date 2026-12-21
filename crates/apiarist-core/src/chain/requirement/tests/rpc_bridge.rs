//! 需求聚合测试：旧入口桥接与 RPC 适配。

use super::{get, list, setup};
use crate::chain::requirement::*;
use serde_json::json;

#[test]
fn legacy_add_bridges_spec_requirement_to_requirement_aggregate() {
    let (_dir, store) = setup();
    let spec = store.create_spec("default", "规格").unwrap();
    let outcome =
        add_from_spec(&store, &spec.id, "REQ-01", "支持导入", Some("退出码为 0")).unwrap();
    assert_eq!(outcome.spec_requirement.key, "REQ-01");
    assert_eq!(outcome.spec_requirement.title, "支持导入");
    assert_eq!(
        outcome.spec_requirement.acceptance.as_deref(),
        Some("退出码为 0")
    );
    assert_eq!(outcome.code, "REQ-001");

    let detail = get(&store, &outcome.requirement_id).unwrap();
    assert_eq!(detail.requirement.title, "支持导入");
    assert_eq!(detail.requirement.status, "initiated");
    assert_eq!(detail.revisions[0].goal, "支持导入");
    assert_eq!(detail.revisions[0].acceptance, "退出码为 0");
    assert_eq!(
        detail.spec_links,
        vec![outcome.spec_requirement.id.clone()],
        "桥接应写 requirement_spec_links"
    );

    let legacy = crate::chain::add_requirement(&store, &spec.id, "REQ-02", "第二条", None).unwrap();
    assert_eq!(legacy.key, "REQ-02");
    assert_eq!(legacy.acceptance, None);
    let all = list(&store, "default", None).unwrap();
    assert_eq!(all.len(), 2);
    let second = all.iter().find(|r| r.code == "REQ-002").unwrap();
    assert_eq!(second.title, "第二条");

    assert!(crate::chain::link(&store, &spec.id, &legacy.id, "asset", "a1", "asset").unwrap());
    let err = add_from_spec(&store, "no-spec", "K", "T", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("需求不存在"), "{err}");
    let err = add_from_spec(&store, &spec.id, "  ", "T", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("key 不能为空"), "{err}");
    let err = add_from_spec(&store, &spec.id, "K", "  ", None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("标题不能为空"), "{err}");
}

#[test]
fn rpc_call_covers_all_methods_and_rejects_unknown_fields() {
    let (_dir, store) = setup();
    let created = call(
        &store,
        "chain/requirement/create",
        &json!({"projectId": "default", "title": "RPC 需求", "goal": "G", "acceptance": "A"}),
    )
    .unwrap();
    let id = created["requirement"]["id"].as_str().unwrap().to_string();
    assert_eq!(created["requirement"]["code"], "REQ-001");

    let listed = call(
        &store,
        "chain/requirement/list",
        &json!({"projectId": "default"}),
    )
    .unwrap();
    assert_eq!(listed["requirements"].as_array().unwrap().len(), 1);

    let got = call(
        &store,
        "chain/requirement/get",
        &json!({"requirementId": id}),
    )
    .unwrap();
    assert_eq!(got["requirement"]["title"], "RPC 需求");
    assert_eq!(got["revisions"].as_array().unwrap().len(), 1);
    assert!(got["specLinks"].as_array().unwrap().is_empty());

    let decided = call(
        &store,
        "chain/requirement/decide",
        &json!({"requirementId": id, "decision": "confirm", "expectedRevision": 1,
                "expectedRound": 1, "channel": "chat_card"}),
    )
    .unwrap();
    assert_eq!(decided["requirement"]["status"], "in_progress");
    assert_eq!(decided["decision"]["actor"], "user");

    let revised = call(
        &store,
        "chain/requirement/revise",
        &json!({"requirementId": id, "mode": "scope_change", "expectedRevision": 1,
                "expectedRound": 1, "channel": "inbox", "acceptance": "A2"}),
    )
    .unwrap();
    assert_eq!(revised["revision"], 2);
    assert_eq!(revised["round"], 2);

    let err = call(
        &store,
        "chain/requirement/decide",
        &json!({"requirementId": id, "decision": "submit", "expectedRevision": 2,
                "expectedRound": 2, "channel": "inbox", "actor": "client"}),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("actor"), "未知字段 actor 应被拒绝：{err}");

    let err = call(
        &store,
        "chain/requirement/create",
        &json!({"projectId": "default"}),
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("参数错误"), "{err}");
    let err = call(&store, "chain/requirement/nope", &json!({}))
        .unwrap_err()
        .to_string();
    assert!(err.contains("未知需求方法"), "{err}");
}
