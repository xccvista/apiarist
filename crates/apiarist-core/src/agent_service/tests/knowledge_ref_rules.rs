//! 修复回归：knowledgeRef v1 只允许全 llm + fanout/copilot，且带知识时不得携带 deps。

use super::super::config::PolicyConfig;
use super::super::workflow_parse::parse_submit;
use serde_json::{json, Map, Value};

fn policy() -> PolicyConfig {
    PolicyConfig {
        allow_task_submit: true,
        allow_commands: true,
        allow_human_tasks: true,
        ..PolicyConfig::default()
    }
}

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().expect("测试入参应为 JSON 对象")
}

fn base(tasks: Value) -> Map<String, Value> {
    obj(json!({
        "requestId": "kn-1",
        "projectId": "p1",
        "title": "知识任务",
        "knowledgeRef": "contract-v1",
        "tasks": tasks
    }))
}

#[test]
fn knowledge_ref_rejects_command_task() {
    let mut args = base(json!([{"title": "A", "kind": "command", "command": "echo hi"}]));
    args.insert("mode".into(), json!("fanout"));
    let err = parse_submit(&args, &policy()).expect_err("v1 不允许 command 任务携带 knowledgeRef");
    assert_eq!(err.code, "INVALID_ARGUMENT");
    assert!(err.message.contains("command"), "{}", err.message);
}

#[test]
fn knowledge_ref_rejects_human_task() {
    // ask 必须是合法对象，否则会先因 ask 类型错误被拒，证明不了「知识授权拒绝 human」。
    let args = base(json!([{"title": "A", "kind": "human", "ask": {"prompt": "确认?"}}]));
    let err = parse_submit(&args, &policy()).expect_err("v1 不允许 human 任务携带 knowledgeRef");
    assert_eq!(err.code, "INVALID_ARGUMENT");
    assert!(
        err.message.contains("human"),
        "拒绝必须来自知识授权限制而不是 ask 类型校验: {}",
        err.message
    );
}

#[test]
fn knowledge_ref_rejects_custom_deps_even_on_llm_tasks() {
    let args = base(json!([{"title": "A"}, {"title": "B", "deps": [0]}]));
    let err = parse_submit(&args, &policy()).expect_err("v1 带知识授权的工作流不允许自定义 deps");
    assert_eq!(err.code, "INVALID_ARGUMENT");
    assert!(
        err.message.contains("deps"),
        "拒绝必须来自 deps 限制: {}",
        err.message
    );
}

#[test]
fn knowledge_ref_rejects_pipeline_mode_instead_of_dropping_deps() {
    let mut args = base(json!([{"title": "A"}, {"title": "B"}]));
    args.insert("mode".into(), json!("pipeline"));
    let err = parse_submit(&args, &policy())
        .expect_err("知识路径无法保证 pipeline 依赖，必须显式拒绝而不是静默丢依赖");
    assert_eq!(err.code, "INVALID_ARGUMENT");
    assert!(err.message.contains("pipeline"), "{}", err.message);
}

#[test]
fn knowledge_ref_accepts_fanout_of_llm_tasks() {
    let mut args = base(json!([{"title": "A"}, {"title": "B"}]));
    args.insert("mode".into(), json!("fanout"));
    let plan = parse_submit(&args, &policy()).expect("全 llm + fanout 应通过解析");
    assert_eq!(plan.knowledge_ref.as_deref(), Some("contract-v1"));
    assert_eq!(plan.tasks.len(), 2);
}
