//! industry 测试：包校验与编辑发布。

use super::super::*;
use super::common::*;
use serde_json::json;

#[test]
fn validation_rejects_bad_shapes() {
    assert!(validate(&json!("x")).iter().any(|e| e.contains("对象")));
    assert!(validate(&json!({"name": "n"}))
        .iter()
        .any(|e| e.contains("id")));
    assert!(validate(&json!({"id": "Bad ID", "name": "n"}))
        .iter()
        .any(|e| e.contains("id 不合法")));
    assert!(
        validate(&json!({"id": "a", "name": "n", "version": "1.0.0.0.0"}))
            .iter()
            .any(|e| e.contains("version"))
    );
    assert!(validate(&json!({"id": "a", "name": "n", "entities": {}}))
        .iter()
        .any(|e| e.contains("entities")));
    assert!(
        validate(&json!({"id": "a", "name": "n", "entities": [1, 2]}))
            .iter()
            .any(|e| e.contains("每一项"))
    );
    assert!(validate(&json!({"id": "a", "name": "n", "artifact": []}))
        .iter()
        .any(|e| e.contains("artifact")));
    assert!(validate(&sample("ok-pack_1")).is_empty());
}

/// 有固定列语义的组必须写全列。列数不足会让注入与视图把后面的列标错标签
/// （真机实测：「回滚方案」被模型读成产物），所以在注册 / 导入时就拦住。
#[test]
fn validation_rejects_wrong_column_count() {
    let short = validate(&json!({
        "id": "a", "name": "n",
        "flows": [["每日站会", "每工作日 09:30"]],
    }));
    assert!(
        short
            .iter()
            .any(|e| e.contains("flows[0]") && e.contains("必须写全 4 列")),
        "{short:?}"
    );
    let long = validate(&json!({
        "id": "a", "name": "n",
        "gates": [["测试通过", "阻断", "多出来的一列"]],
    }));
    assert!(long.iter().any(|e| e.contains("gates[0]")), "{long:?}");
    // 列数写全的包照常通过；没有列语义的组不受影响
    assert!(validate(&sample("ok-columns")).is_empty());
    assert!(validate(&json!({
        "id": "a", "name": "n",
        "evidence": [["测试", "exit=0", "机器", "额外列也无所谓"]],
    }))
    .is_empty());
}

#[test]
fn edit_publish_roundtrip_and_diff() {
    let (_dir, store) = setup();
    let pack = register(&store, &sample("software"), "tester", None).unwrap();
    assert_eq!(pack.rev, 1);

    let mut next = sample("software");
    next["name"] = json!("软件交付 2");
    next["entities"] = json!([["需求", ["状态", "负责人"]]]);
    let draft = edit(&store, "software", &next, "tester", Some("扩展实体")).unwrap();
    assert_eq!(draft.rev, 2);
    assert_eq!(draft.changes["changedCount"], 2);
    assert!(draft.changes["fields"]["name"]["before"] == json!("软件交付"));
    // 正式修订不受影响。
    assert_eq!(store.get_industry_pack("software").unwrap().unwrap().rev, 1);

    let rev = publish(&store, "software", "tester", Some("发布")).unwrap();
    assert_eq!(rev.rev, 2);
    assert_eq!(rev.data["name"], "软件交付 2");
    assert!(store.get_pack_draft("software").unwrap().is_none());
}

#[test]
fn field_level_patch_updates_draft() {
    let (_dir, store) = setup();
    register(&store, &sample("software"), "tester", None).unwrap();

    let draft = patch_draft(&store, "software", "/name", &json!("软件交付 v2"), "tester").unwrap();
    assert_eq!(draft.data["name"], json!("软件交付 v2"));
    assert!(draft.changes["changedCount"].as_i64().unwrap_or(0) >= 1);

    // 支持点路径。
    let draft = patch_draft(&store, "software", "summary", &json!("新摘要"), "tester").unwrap();
    assert_eq!(draft.data["summary"], json!("新摘要"));

    // id 不可改；不存在字段不可新增。
    assert!(patch_draft(&store, "software", "/id", &json!("x"), "tester").is_err());
    assert!(patch_draft(&store, "software", "/nope", &json!(1), "tester").is_err());
}
