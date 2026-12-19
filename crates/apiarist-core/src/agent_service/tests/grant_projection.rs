//! 受控知识授权 Grant 构造（由受信配置定义 + 当前已发布目录生成）。

use super::super::config::KnowledgeGrantDef;
use super::super::service::AgentService;
use serde_json::{json, Value};

fn def() -> KnowledgeGrantDef {
    KnowledgeGrantDef {
        reference: "ref-1".into(),
        project_id: "p1".into(),
        spec_id: "spec-1".into(),
        primary: "node-a".into(),
        references: vec!["node-b".into()],
        budget_bytes: 8000,
    }
}

fn wrapper() -> Value {
    json!({
        "projectId": "p1",
        "page": {
            "state": "current",
            "stamp": {"version": "v2", "effective_hash": "eff-2"},
            "catalog": {
                "nodes": {"node-a": {"title": "A"}, "node-b": {"title": "B"}, "node-c": {"title": "C"}},
                "sentences": {
                    "s1": {
                        "node": "node-a",
                        "origins": [{"reference": "src/a.rs", "hash": "h1"}],
                        "proof": {"evidence": "proof-a"}
                    },
                    "s2": {
                        "node": "node-b",
                        "origins": [{"reference": "src/b.rs"}, {"reference": "src/a.rs"}]
                    },
                    "s3": {"node": "node-c", "origins": [{"reference": "src/c.rs"}]}
                }
            }
        }
    })
}

#[test]
fn grant_collects_only_authorized_nodes_and_their_sources() {
    let grant = AgentService::build_scope_grant(&def(), &wrapper()).expect("授权构造应成功");
    assert_eq!(
        grant["specId"],
        json!("spec-1"),
        "内核 Grant 字段为 camelCase"
    );
    assert_eq!(
        grant["stamp"],
        json!({"version": "v2", "effective_hash": "eff-2"})
    );
    assert_eq!(grant["primary"], json!("node-a"));
    assert_eq!(grant["references"], json!(["node-b"]));
    assert_eq!(grant["sentences"], json!(["s1", "s2"]));
    assert_eq!(
        grant["sources"],
        json!(["proof-a", "src/a.rs", "src/b.rs"]),
        "sources 只能来自授权句子，且去重排序"
    );
    assert_eq!(grant["budgetBytes"], json!(8000));
    assert!(grant.get("spec_id").is_none(), "不得混用 snake_case 字段");
    assert!(
        !grant.to_string().contains("node-c"),
        "未授权节点的句子与来源不得进入 Grant"
    );
}

#[test]
fn grant_rejects_primary_missing_from_catalog() {
    let mut d = def();
    d.primary = "missing".into();
    let err = AgentService::build_scope_grant(&d, &wrapper()).expect_err("主节点缺失应拒绝");
    assert_eq!(err.code, "KNOWLEDGE_UNAVAILABLE");
}

#[test]
fn grant_rejects_empty_or_non_current_release() {
    let empty = json!({"page": {"state": "empty"}});
    let err = AgentService::build_scope_grant(&def(), &empty).expect_err("无当前发布应拒绝");
    assert_eq!(err.code, "KNOWLEDGE_UNAVAILABLE");

    let history = json!({"page": {"state": "history"}});
    let err = AgentService::build_scope_grant(&def(), &history).expect_err("历史版本不能建立授权");
    assert_eq!(err.code, "KNOWLEDGE_UNAVAILABLE");
}

#[test]
fn grant_rejects_when_authorized_nodes_have_no_sentences() {
    let w = json!({
        "page": {
            "state": "current",
            "stamp": {"version": "v1", "effective_hash": "e"},
            "catalog": {
                "nodes": {"node-a": {}},
                "sentences": {"s": {"node": "other"}}
            }
        }
    });
    let mut d = def();
    d.references.clear();
    let err = AgentService::build_scope_grant(&d, &w).expect_err("范围内没有句子应拒绝");
    assert_eq!(err.code, "KNOWLEDGE_UNAVAILABLE");
    assert!(err.message.contains("没有已发布句子"), "{}", err.message);
}
