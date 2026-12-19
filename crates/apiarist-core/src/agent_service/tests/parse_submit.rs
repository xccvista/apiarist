//! task_submit 入参解析与策略边界（纯函数）。

use super::super::config::PolicyConfig;
use super::super::workflow_parse::parse_submit;
use serde_json::{json, Map, Value};

fn policy() -> PolicyConfig {
    PolicyConfig {
        allow_task_submit: true,
        max_tasks_per_workflow: 3,
        max_concurrency: 2,
        ..PolicyConfig::default()
    }
}

fn obj(v: Value) -> Map<String, Value> {
    v.as_object().cloned().expect("测试入参应为 JSON 对象")
}

fn submit(tasks: Value) -> Value {
    json!({
        "requestId": "req-1",
        "projectId": "p1",
        "title": "分析模块",
        "tasks": tasks
    })
}

#[test]
fn valid_submit_parses_defaults_and_dag_deps() {
    let args = obj(submit(json!([
        {"title": "A"},
        {"title": "B"},
        {"title": "C", "deps": [0, 1], "role": "review"}
    ])));
    let plan = parse_submit(&args, &policy()).expect("合法提交应解析成功");
    assert_eq!(plan.mode, "fanout");
    assert_eq!(plan.join, "all");
    assert_eq!(plan.concurrency, 1);
    assert_eq!(plan.isolation, "none");
    assert_eq!(plan.tasks.len(), 3);
    assert_eq!(plan.tasks[2].deps, vec![0, 1]);
    assert_eq!(plan.tasks[0].kind, "llm");
}

#[test]
fn unknown_top_level_field_is_rejected() {
    let mut args = obj(submit(json!([{"title": "A"}])));
    args.insert("permission".into(), json!("admin"));
    let err = parse_submit(&args, &policy()).expect_err("调用方自声明的权限字段必须拒绝");
    assert_eq!(err.code, "INVALID_ARGUMENT");
    assert!(err.message.contains("permission"), "{}", err.message);
}

#[test]
fn task_count_above_policy_limit_is_denied() {
    let args = obj(submit(json!([
        {"title": "A"}, {"title": "B"}, {"title": "C"}, {"title": "D"}
    ])));
    let err = parse_submit(&args, &policy()).expect_err("超过 maxTasksPerWorkflow 应拒绝");
    assert_eq!(err.code, "POLICY_DENIED");
    assert!(err.message.contains("策略上限"), "{}", err.message);
}

#[test]
fn concurrency_above_policy_limit_is_denied() {
    let mut args = obj(submit(json!([{"title": "A"}])));
    args.insert("concurrency".into(), json!(3));
    let err = parse_submit(&args, &policy()).expect_err("超过 maxConcurrency 应拒绝");
    assert_eq!(err.code, "POLICY_DENIED");
}

#[test]
fn worktree_isolation_requires_policy_opt_in() {
    let mut args = obj(submit(json!([{"title": "A"}])));
    args.insert("isolation".into(), json!("worktree"));
    let err = parse_submit(&args, &policy()).expect_err("未开放 worktree 应拒绝");
    assert_eq!(err.code, "POLICY_DENIED");
    let mut relaxed = policy();
    relaxed.allow_worktree_isolation = true;
    let plan = parse_submit(&args, &relaxed).expect("开放后应接受");
    assert_eq!(plan.isolation, "worktree");
}

#[test]
fn command_and_human_tasks_are_denied_by_default() {
    let command = obj(submit(
        json!([{"title": "run", "kind": "command", "command": "echo hi"}]),
    ));
    let err = parse_submit(&command, &policy()).expect_err("默认不允许 command");
    assert_eq!(err.code, "POLICY_DENIED");

    let human = obj(submit(
        json!([{"title": "ask", "kind": "human", "ask": {"question": "?"}}]),
    ));
    let err = parse_submit(&human, &policy()).expect_err("默认不允许 human");
    assert_eq!(err.code, "POLICY_DENIED");
}

#[test]
fn command_requires_command_and_rejects_ask() {
    let mut relaxed = policy();
    relaxed.allow_commands = true;
    let missing = obj(submit(json!([{"title": "run", "kind": "command"}])));
    let err = parse_submit(&missing, &relaxed).expect_err("command 任务缺少 command");
    assert_eq!(err.code, "INVALID_ARGUMENT");
    let wrong = obj(submit(json!([
        {"title": "run", "kind": "command", "command": "echo hi", "ask": {"q": "?"}}
    ])));
    let err = parse_submit(&wrong, &relaxed).expect_err("command 不接受 ask");
    assert_eq!(err.code, "INVALID_ARGUMENT");
}

#[test]
fn human_task_requires_object_ask() {
    let mut relaxed = policy();
    relaxed.allow_human_tasks = true;
    let missing = obj(submit(json!([{"title": "ask", "kind": "human"}])));
    let err = parse_submit(&missing, &relaxed).expect_err("human 需要 ask 对象");
    assert_eq!(err.code, "INVALID_ARGUMENT");
    let ok = obj(submit(
        json!([{"title": "ask", "kind": "human", "ask": {"question": "继续?"}}]),
    ));
    let plan = parse_submit(&ok, &relaxed).expect("对象 ask 应接受");
    assert_eq!(plan.tasks[0].kind, "human");
}

#[test]
fn deps_out_of_range_and_self_dependency_are_rejected() {
    let out = obj(submit(json!([{"title": "A", "deps": [1]}])));
    let err = parse_submit(&out, &policy()).expect_err("deps 越界应拒绝");
    assert_eq!(err.code, "INVALID_ARGUMENT");
    assert!(err.message.contains("越界"), "{}", err.message);

    let own = obj(submit(json!([{"title": "A", "deps": [0]}])));
    let err = parse_submit(&own, &policy()).expect_err("自依赖应拒绝");
    assert!(err.message.contains("依赖自身"), "{}", err.message);
}

#[test]
fn circular_dependency_is_rejected() {
    let cyclic = obj(submit(json!([
        {"title": "A", "deps": [1]},
        {"title": "B", "deps": [0]}
    ])));
    let err = parse_submit(&cyclic, &policy()).expect_err("循环依赖必须拒绝");
    assert_eq!(err.code, "INVALID_ARGUMENT");
    assert!(err.message.contains("循环依赖"), "{}", err.message);
}

#[test]
fn knowledge_ref_rejects_deps_and_human_in_v1() {
    let mut args = obj(submit(json!([
        {"title": "A"},
        {"title": "B", "deps": [0]}
    ])));
    args.insert("knowledgeRef".into(), json!("g1"));
    let err = parse_submit(&args, &policy()).expect_err("v1 带 knowledgeRef 不支持 deps");
    assert_eq!(err.code, "INVALID_ARGUMENT");
    assert!(err.message.contains("deps"), "{}", err.message);

    let mut relaxed = policy();
    relaxed.allow_human_tasks = true;
    let mut args = obj(submit(json!([
        {"title": "A"},
        {"title": "ask", "kind": "human", "ask": {"question": "?"}}
    ])));
    args.insert("knowledgeRef".into(), json!("g1"));
    let err = parse_submit(&args, &relaxed).expect_err("v1 带 knowledgeRef 不支持 human");
    assert!(err.message.contains("human"), "{}", err.message);
}

#[test]
fn require_local_only_policy_forces_local_only_flag() {
    let mut pol = policy();
    pol.require_local_only = true;
    let plan = parse_submit(&obj(submit(json!([{"title": "A"}]))), &pol)
        .expect("强制 localOnly 下普通提交应成功");
    assert!(plan.local_only, "策略 requireLocalOnly 必须覆盖缺省 false");
}

#[test]
fn budget_ms_range_is_checked() {
    let mut args = obj(submit(json!([{"title": "A"}])));
    args.insert("budgetMs".into(), json!(500));
    let err = parse_submit(&args, &policy()).expect_err("budgetMs 下界 1000");
    assert_eq!(err.code, "INVALID_ARGUMENT");
}
