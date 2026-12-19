//! 外部服务策略配置校验与工具可见性（默认拒绝）。

use super::super::config::ServiceConfig;
use super::super::schemas::{capability_enabled, enabled_tool_specs, Capability};

fn parse(raw: &str) -> ServiceConfig {
    toml::from_str(raw).expect("策略 TOML 应可解析")
}

#[test]
fn minimal_config_defaults_deny_all_opt_in_capabilities() {
    let cfg = parse(
        r#"
callerId = "ext-agent"
[policy]
allowedProjects = ["p1"]
"#,
    );
    cfg.validate().expect("最小配置应通过校验");
    assert!(!cfg.policy.allow_task_submit, "默认不开放任务提交");
    assert!(
        !cfg.policy.allow_explicit_model,
        "默认不允许调用方指定具体模型"
    );
    assert!(
        !cfg.policy.require_local_only,
        "localOnly 由调用方按需声明或策略强制"
    );
    assert!(cfg.policy.allowed_projects == vec!["p1".to_string()]);
    assert!(!capability_enabled(&cfg, Capability::TaskSubmit));
    assert!(!capability_enabled(&cfg, Capability::TaskControl));
    assert!(!capability_enabled(&cfg, Capability::KnowledgeQuery));
    assert!(!capability_enabled(&cfg, Capability::KnowledgePropose));
    let names: Vec<&str> = enabled_tool_specs(&cfg).iter().map(|t| t.name).collect();
    assert_eq!(
        names,
        vec![
            "apiarist_capabilities",
            "apiarist_project_list",
            "apiarist_models",
            "apiarist_task_status",
            "apiarist_task_result",
            "apiarist_events"
        ],
        "默认暴露发现与只读查询工具，写能力与知识工具默认关闭"
    );
}

#[test]
fn enabled_capabilities_expand_tool_list_in_schema_order() {
    let cfg = parse(
        r#"
callerId = "ext-agent"
[policy]
allowedProjects = ["p1"]
allowTaskSubmit = true
allowTaskControl = true
allowKnowledgeQuery = true
allowKnowledgePropose = true
"#,
    );
    cfg.validate().expect("显式开关配置应合法");
    let names: Vec<&str> = enabled_tool_specs(&cfg).iter().map(|t| t.name).collect();
    assert_eq!(names.len(), 10, "开启四项能力后应暴露全部 10 个工具");
    assert_eq!(names[0], "apiarist_capabilities");
    assert_eq!(names[9], "apiarist_knowledge_propose");
}

#[test]
fn unknown_config_field_is_rejected() {
    let err = toml::from_str::<ServiceConfig>(
        r#"
callerId = "ext-agent"
[policy]
allowedProjects = ["p1"]
allowTaskSubmitt = true
"#,
    )
    .expect_err("拼错的策略字段必须解析失败而不是静默忽略");
    assert!(
        err.to_string().contains("allowTaskSubmitt"),
        "错误信息应指出未知字段: {err}"
    );
}

#[test]
fn empty_caller_id_fails_validation() {
    let cfg = parse(
        r#"
callerId = "   "
[policy]
allowedProjects = ["p1"]
"#,
    );
    let err = cfg.validate().expect_err("空 callerId 必须拒绝");
    assert!(
        err.to_string().contains("callerId"),
        "错误应指向 callerId: {err}"
    );
}

#[test]
fn policy_bounds_are_enforced() {
    let cfg = parse(
        r#"
callerId = "ext-agent"
[policy]
maxTasksPerWorkflow = 6
maxConcurrency = 2
"#,
    );
    let err = cfg.validate().expect_err("任务数上限必须是 1–5");
    assert!(err.to_string().contains("maxTasksPerWorkflow"), "{err}");
}

#[test]
fn duplicate_grant_ref_and_primary_self_reference_are_rejected() {
    let dup = parse(
        r#"
callerId = "ext-agent"
[policy]
allowedProjects = ["p1"]
[[knowledge.grants]]
ref = "g1"
projectId = "p1"
specId = "s1"
primary = "n1"
[[knowledge.grants]]
ref = "g1"
projectId = "p1"
specId = "s1"
primary = "n2"
"#,
    );
    let err = dup.validate().expect_err("重复 ref 必须拒绝");
    assert!(err.to_string().contains("重复"), "{err}");

    let self_ref = parse(
        r#"
callerId = "ext-agent"
[policy]
allowedProjects = ["p1"]
[[knowledge.grants]]
ref = "g1"
projectId = "p1"
specId = "s1"
primary = "n1"
references = ["n1"]
"#,
    );
    let err = self_ref
        .validate()
        .expect_err("references 含 primary 必须拒绝");
    assert!(err.to_string().contains("primary"), "{err}");
}

#[test]
fn project_allowlist_is_exact_match_and_empty_by_default() {
    let cfg = parse(
        r#"
callerId = "ext-agent"
[policy]
allowedProjects = ["p1"]
"#,
    );
    assert!(cfg.project_allowed("p1"));
    assert!(!cfg.project_allowed("p2"));
    assert!(!cfg.project_allowed(""));
}
