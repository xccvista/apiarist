//! 模型解析链与 localOnly 预检（模型目录 ADR 0040）。

use super::super::config::ServiceConfig;
use super::super::inspect::{EndpointInfo, RoleInfo};
use super::super::inspect_catalog::parse_catalog;
use super::super::resolve::{pick_named, ResolvedModel, Routing};
use super::super::service::AgentService;
use serde_json::{json, Value};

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
        RoleInfo {
            role: "stale".into(),
            model: "old-qwen".into(),
        },
    ]
}

fn catalog_json(default_route: Value) -> Value {
    json!({
        "catalogRevision": 4,
        "catalog": [
            {"endpoint_id": "local-a", "model": "qwen-local", "status": "active", "meta": {}, "profile": {}},
            {"endpoint_id": "local-a", "model": "shared-model", "status": "active", "meta": {}, "profile": {}},
            {"endpoint_id": "cloud-b", "model": "gpt-cloud", "status": "active", "meta": {}, "profile": {}},
            {"endpoint_id": "cloud-b", "model": "shared-model", "status": "active", "meta": {}, "profile": {}},
            {"endpoint_id": "local-a", "model": "old-qwen", "status": "retired", "meta": {},
             "profile": {"replaced_by": ["qwen-local", "shared-model"]}}
        ],
        "defaultRoute": default_route,
    })
}

fn routing() -> Routing {
    Routing {
        endpoints: endpoints(),
        roles: roles(),
        catalog: parse_catalog(&catalog_json(
            json!({"endpointId": "local-a", "model": "shared-model"}),
        )),
    }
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
    let got = AgentService::resolve_task_model(&routing(), Some("shared-model"), Some("review"))
        .expect("shared-model 存在于两端点");
    assert_eq!(got.endpoint_id, "local-a", "同名模型优先默认端点");
    assert_eq!(got.model, "shared-model");
}

#[test]
fn role_binding_resolves_when_no_explicit_model() {
    let got = AgentService::resolve_task_model(&routing(), None, Some("review"))
        .expect("review 角色有绑定");
    assert_eq!(got.endpoint_id, "cloud-b");
    assert_eq!(got.model, "gpt-cloud");
}

#[test]
fn blank_role_binding_uses_explicit_default_route() {
    let got = AgentService::resolve_task_model(&routing(), None, Some("blank"))
        .expect("空绑定落到默认路由");
    assert_eq!(got.endpoint_id, "local-a");
    assert_eq!(
        got.model, "shared-model",
        "默认路由取内核 defaultRoute，而非端点首模型"
    );
}

#[test]
fn unknown_role_is_rejected_without_silent_fallback() {
    let err = AgentService::resolve_task_model(&routing(), None, Some("nope"))
        .expect_err("未知角色应报错而不是静默回落默认端点");
    assert_eq!(err.code, "INVALID_ARGUMENT");
}

#[test]
fn unknown_explicit_model_returns_model_not_found() {
    let err = AgentService::resolve_task_model(&routing(), Some("missing"), None)
        .expect_err("不存在的显式模型必须报错");
    assert_eq!(err.code, "MODEL_NOT_FOUND");
}

#[test]
fn retired_explicit_model_returns_model_retired_with_replacements() {
    let err = AgentService::resolve_task_model(&routing(), Some("old-qwen"), None)
        .expect_err("已下线模型必须报 MODEL_RETIRED");
    assert_eq!(err.code, "MODEL_RETIRED");
    let details = err.details.expect("MODEL_RETIRED 应带 details");
    assert_eq!(details["model"], json!("old-qwen"));
    assert_eq!(
        details["replacedBy"],
        json!(["qwen-local", "shared-model"]),
        "替代列表应结构化返回，供调用方改选"
    );
}

#[test]
fn role_bound_to_retired_model_fails_loudly() {
    let err = AgentService::resolve_task_model(&routing(), None, Some("stale"))
        .expect_err("角色绑定到已下线模型时不得回落默认路由");
    assert_eq!(err.code, "MODEL_RETIRED");
    assert!(
        err.message.contains("role") || err.message.contains("角色"),
        "{}",
        err.message
    );
}

#[test]
fn no_default_route_returns_model_not_found() {
    let empty_route = Routing {
        endpoints: endpoints(),
        roles: roles(),
        catalog: parse_catalog(&catalog_json(Value::Null)),
    };
    let err =
        AgentService::resolve_task_model(&empty_route, None, None).expect_err("没有默认路由应报错");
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
