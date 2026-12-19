//! 模型解析链与 localOnly 预检。

use super::super::config::ServiceConfig;
use super::super::inspect::{EndpointInfo, RoleInfo};
use super::super::resolve::{pick_named, ResolvedModel};
use super::super::service::AgentService;

fn endpoints() -> Vec<EndpointInfo> {
    vec![
        EndpointInfo {
            id: "local-a".into(),
            name: "本地A".into(),
            models: vec!["qwen-local".into(), "shared-model".into()],
            is_default: true,
        },
        EndpointInfo {
            id: "cloud-b".into(),
            name: "云端B".into(),
            models: vec!["gpt-cloud".into(), "shared-model".into()],
            is_default: false,
        },
    ]
}

fn roles() -> Vec<RoleInfo> {
    vec![
        RoleInfo {
            role: "analysis".into(),
            model: "qwen-local".into(),
        },
        RoleInfo {
            role: "review".into(),
            model: "gpt-cloud".into(),
        },
        RoleInfo {
            role: "blank".into(),
            model: "".into(),
        },
    ]
}

fn local_config() -> ServiceConfig {
    toml::from_str(
        r#"
callerId = "ext"
[policy]
allowedProjects = ["p1"]
[models]
localEndpoints = ["local-a"]
"#,
    )
    .expect("配置可解析")
}

#[test]
fn explicit_model_wins_and_prefers_default_endpoint() {
    let got = AgentService::resolve_task_model(
        &endpoints(),
        &roles(),
        Some("shared-model"),
        Some("review"),
    )
    .expect("shared-model 存在于两端点");
    assert_eq!(got.endpoint_id, "local-a", "同名模型优先默认端点");
    assert_eq!(got.model, "shared-model");
}

#[test]
fn role_binding_resolves_when_no_explicit_model() {
    let got = AgentService::resolve_task_model(&endpoints(), &roles(), None, Some("review"))
        .expect("review 角色有绑定");
    assert_eq!(got.endpoint_id, "cloud-b");
    assert_eq!(got.model, "gpt-cloud");
}

#[test]
fn blank_role_binding_falls_back_to_default_endpoint_first_model() {
    let got = AgentService::resolve_task_model(&endpoints(), &roles(), None, Some("blank"))
        .expect("空绑定回落到默认端点");
    assert_eq!(got.endpoint_id, "local-a");
    assert_eq!(got.model, "qwen-local");
}

#[test]
fn unknown_role_is_rejected_without_silent_fallback() {
    let err = AgentService::resolve_task_model(&endpoints(), &roles(), None, Some("nope"))
        .expect_err("未知角色应报错而不是静默回落默认端点");
    assert_eq!(err.code, "INVALID_ARGUMENT");
}

#[test]
fn unknown_explicit_model_returns_model_not_found() {
    let err = AgentService::resolve_task_model(&endpoints(), &roles(), Some("missing"), None)
        .expect_err("不存在的显式模型必须报错");
    assert_eq!(err.code, "MODEL_NOT_FOUND");
}

#[test]
fn no_default_endpoint_returns_model_not_found() {
    let no_default: Vec<EndpointInfo> = endpoints()
        .into_iter()
        .map(|mut e| {
            e.is_default = false;
            e
        })
        .collect();
    let err = AgentService::resolve_task_model(&no_default, &roles(), None, None)
        .expect_err("没有默认端点应报错");
    assert_eq!(err.code, "MODEL_NOT_FOUND");
}

#[test]
fn pick_named_uses_default_endpoint_among_matches() {
    let eps = endpoints();
    let hit = pick_named(&eps, "shared-model").expect("应有匹配端点");
    assert_eq!(hit.id, "local-a");
}

#[test]
fn local_only_accepts_all_local_resolutions() {
    let cfg = local_config();
    let resolved = vec![ResolvedModel {
        endpoint_id: "local-a".into(),
        model: "qwen-local".into(),
    }];
    AgentService::ensure_local_only(&cfg, &endpoints(), &resolved)
        .expect("任务与默认端点均为本地时应通过");
}

#[test]
fn local_only_rejects_task_resolved_to_remote_endpoint() {
    let cfg = local_config();
    let resolved = vec![ResolvedModel {
        endpoint_id: "cloud-b".into(),
        model: "gpt-cloud".into(),
    }];
    let err = AgentService::ensure_local_only(&cfg, &endpoints(), &resolved)
        .expect_err("任务落到云端端点应拒绝");
    assert_eq!(err.code, "MODEL_NOT_LOCAL");
}

#[test]
fn local_only_rejects_remote_default_even_if_tasks_are_local() {
    let mut eps = endpoints();
    eps[0].is_default = false;
    eps[1].is_default = true;
    let cfg = local_config();
    let resolved = vec![ResolvedModel {
        endpoint_id: "local-a".into(),
        model: "qwen-local".into(),
    }];
    let err = AgentService::ensure_local_only(&cfg, &eps, &resolved)
        .expect_err("默认端点非本地时窗口核对可能回落云端，必须拒绝");
    assert_eq!(err.code, "MODEL_NOT_LOCAL");
}
