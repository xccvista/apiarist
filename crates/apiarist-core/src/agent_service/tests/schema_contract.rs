//! 工具 JSON Schema 与运行时入参口径一致性（P2-01）。

use super::super::config::PolicyConfig;
use super::super::schemas::spec_by_name;
use super::super::workflow_parse::parse_submit;
use serde_json::{json, Value};

fn props(tool: &str) -> Value {
    spec_by_name(tool).expect("工具应存在").schema["properties"].clone()
}

fn allows_null(schema: &Value) -> bool {
    match schema.get("type") {
        Some(Value::Array(types)) => types.iter().any(|t| t == "null"),
        _ => false,
    }
}

#[test]
fn optional_fields_in_schema_allow_null_like_runtime() {
    let submit = props("apiarist_task_submit");
    for field in [
        "mode",
        "joinSemantics",
        "concurrency",
        "isolation",
        "knowledgeRef",
        "localOnly",
        "budgetMs",
    ] {
        assert!(allows_null(&submit[field]), "submit.{field} 应允许 null");
    }
    let task = &submit["tasks"]["items"]["properties"];
    for field in [
        "description",
        "kind",
        "model",
        "role",
        "command",
        "deps",
        "ask",
    ] {
        assert!(allows_null(&task[field]), "task.{field} 应允许 null");
    }
    for tool in [
        "apiarist_task_status",
        "apiarist_task_result",
        "apiarist_events",
    ] {
        let p = props(tool);
        assert!(
            allows_null(&p["workflowId"]),
            "{tool}.workflowId 应允许 null"
        );
        assert!(allows_null(&p["taskId"]), "{tool}.taskId 应允许 null");
    }
    for field in ["afterSeq", "afterRevision", "limit", "waitSeconds"] {
        assert!(
            allows_null(&props("apiarist_events")[field]),
            "events.{field}"
        );
    }
    let kq = props("apiarist_knowledge_query");
    assert!(
        allows_null(&kq["nodeIds"]),
        "knowledge_query.nodeIds 应允许 null"
    );
    assert!(
        allows_null(&kq["maxBytes"]),
        "knowledge_query.maxBytes 应允许 null"
    );
    assert!(
        allows_null(&props("apiarist_knowledge_propose")["snapshotId"]),
        "knowledge_propose.snapshotId 应允许 null"
    );
}

#[test]
fn enum_optional_fields_include_null_and_runtime_rejects_blank() {
    let submit = props("apiarist_task_submit");
    let mode = &submit["mode"];
    assert!(mode["enum"]
        .as_array()
        .is_some_and(|e| e.contains(&json!(null))));
    let kind = &submit["tasks"]["items"]["properties"]["kind"];
    assert!(kind["enum"]
        .as_array()
        .is_some_and(|e| e.contains(&json!(null))));

    let policy = PolicyConfig {
        allow_task_submit: true,
        max_tasks_per_workflow: 3,
        max_concurrency: 2,
        ..PolicyConfig::default()
    };
    let base = json!({
        "requestId": "schema-1", "projectId": "p1", "title": "t",
        "tasks": [{"title": "a"}]
    });
    // 显式 null 等同省略，解析默认值。
    let mut null_args = base.clone();
    null_args["mode"] = json!(null);
    null_args["tasks"][0]["kind"] = json!(null);
    let parsed = parse_submit(null_args.as_object().expect("对象"), &policy)
        .expect("可选字段 null 应与省略等价");
    assert_eq!(parsed.mode, "fanout");
    assert_eq!(parsed.tasks[0].kind, "llm");
    // 空白字符串不是 null：运行时拒绝，Schema 的 pattern 同样拒绝。
    let mut blank = base;
    blank["mode"] = json!("   ");
    let err = parse_submit(blank.as_object().expect("对象"), &policy)
        .expect_err("空白可选字符串应被拒绝");
    assert_eq!(err.code, "INVALID_ARGUMENT");
}

#[test]
fn required_strings_reject_blank_and_node_ids_require_min_items() {
    for (tool, field) in [
        ("apiarist_task_submit", "requestId"),
        ("apiarist_task_submit", "projectId"),
        ("apiarist_task_submit", "title"),
        ("apiarist_task_control", "requestId"),
        ("apiarist_task_control", "projectId"),
        ("apiarist_task_control", "taskId"),
        ("apiarist_knowledge_propose", "requestId"),
        ("apiarist_knowledge_propose", "projectId"),
        ("apiarist_knowledge_propose", "specId"),
        ("apiarist_knowledge_propose", "title"),
        ("apiarist_knowledge_propose", "body"),
    ] {
        assert_eq!(
            props(tool)[field]["pattern"],
            json!("\\S"),
            "{tool}.{field} 应拒绝纯空白串"
        );
    }
    let node_ids = &props("apiarist_knowledge_query")["nodeIds"];
    assert_eq!(node_ids["minItems"], json!(1));
    assert_eq!(node_ids["items"]["pattern"], json!("\\S"));
}

#[test]
fn human_ask_rejects_unknown_nested_fields_like_schema() {
    let submit = props("apiarist_task_submit");
    let ask_schema = &submit["tasks"]["items"]["properties"]["ask"];
    assert_eq!(ask_schema["additionalProperties"], json!(false));
    let branch_item = &ask_schema["properties"]["branches"]["additionalProperties"]["items"];
    assert_eq!(branch_item["additionalProperties"], json!(false));

    let policy = PolicyConfig {
        allow_task_submit: true,
        allow_human_tasks: true,
        max_tasks_per_workflow: 3,
        max_concurrency: 2,
        ..PolicyConfig::default()
    };
    let base = json!({
        "requestId": "ask-1", "projectId": "p1", "title": "t",
        "tasks": [{
            "title": "human",
            "kind": "human",
            "ask": {
                "question": "继续？",
                "options": ["继续"],
                "branches": { "继续": [{ "title": "next" }] }
            }
        }]
    });
    let parsed =
        parse_submit(base.as_object().expect("对象"), &policy).expect("合法 ask 应解析通过");
    assert!(parsed.tasks[0].ask.is_some());

    let mut top_extra = base.clone();
    top_extra["tasks"][0]["ask"]["unknown"] = json!(1);
    let err = parse_submit(top_extra.as_object().expect("对象"), &policy)
        .expect_err("ask 顶层未知字段应被拒绝");
    assert_eq!(err.code, "INVALID_ARGUMENT");
    assert!(err.message.contains("unknown"), "{}", err.message);

    let mut branch_extra = base;
    branch_extra["tasks"][0]["ask"]["branches"]["继续"][0]["unknown"] = json!(1);
    let err = parse_submit(branch_extra.as_object().expect("对象"), &policy)
        .expect_err("分支模板未知字段应被拒绝");
    assert_eq!(err.code, "INVALID_ARGUMENT");
    assert!(err.message.contains("unknown"), "{}", err.message);
}
