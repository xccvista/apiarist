//! 对外模型视图：active 画像/并发约束投影、退役条目的字段屏蔽与通知、角色解析与策略告警。

use super::super::inspect::parse_endpoints;
use super::super::inspect::parse_roles;
use super::super::inspect_catalog::parse_catalog;
use super::super::inspect_catalog_view::models_view;
use serde_json::{json, Value};

fn snapshot() -> Value {
    json!({
        "catalogRevision": 7,
        "endpoints": [
            {"id": "ep-local", "name": "本地", "base_url": "http://secret/v1",
             "api_key_ref": "keychain:ref", "models": ["m-active"], "is_default": true},
            {"id": "ep-cloud", "name": "云端", "base_url": "http://cloud/v1",
             "models": ["m-cloud"], "is_default": false}
        ],
        "catalog": [
            {
                "endpoint_id": "ep-local", "model": "m-active", "status": "active",
                "meta": {"context_window": 262144, "vision": true, "tool_calling": true,
                         "reasoning": true, "reasoning_efforts": ["low", "high"], "state": "resident"},
                "profile": {"max_concurrency": 4, "context_window": 131072, "vision": false,
                            "tags": ["review", "narrow-edit"], "use_cases": ["代码审阅"],
                            "strengths": ["指令遵循好"], "limits": ["长上下文退化"],
                            "recommended_roles": ["review"]}
            },
            {
                "endpoint_id": "ep-local", "model": "m-old", "status": "retired",
                "meta": {"context_window": 999999, "vision": true},
                "profile": {"tags": ["legacy-tag"], "strengths": ["legacy-strength"],
                            "context_window": 999999, "replaced_by": ["m-active", "m-cloud"]},
                "retired_at": "2026-12-21T00:00:00+08:00"
            },
            {
                "endpoint_id": "ep-cloud", "model": "m-cloud", "status": "active",
                "meta": {"context_window": 8192}, "profile": {}
            }
        ],
        "gates": [
            {"endpointId": "ep-local", "concurrencyGroup": "group-a", "exclusiveModel": true, "defaultMaxConcurrency": 1},
            {"endpointId": "ep-cloud", "concurrencyGroup": "ep-cloud", "exclusiveModel": false, "defaultMaxConcurrency": 2}
        ],
        "notices": [
            {"revision": 6, "kind": "model_retired", "endpoint_id": "ep-local", "model": "m-old",
             "replaced_by": ["m-active", "m-cloud"]},
            {"revision": 7, "kind": "model_added", "endpoint_id": "ep-local", "model": "m-active"}
        ],
        "defaultRoute": {"endpointId": "ep-local", "model": "m-active"}
    })
}

fn roles() -> Vec<super::super::inspect::RoleInfo> {
    parse_roles(&json!({"roles": [
        {"role": "review", "model": "m-active"},
        {"role": "implement", "model": "m-old"},
        {"role": "research", "model": "m-ghost"},
        {"role": "refactor", "model": ""}
    ]}))
}

#[test]
fn retired_model_is_dropped_from_models_and_shielded_in_notices() {
    let snap = snapshot();
    let eps = parse_endpoints(&snap);
    let catalog = parse_catalog(&snap);
    let view = models_view(&eps, &roles(), &catalog, &["ep-local".into()], &[]);

    let models = view["models"].as_array().expect("models 应为数组");
    assert_eq!(models.len(), 2, "只应列出 active 模型");
    assert!(
        models.iter().all(|m| m["model"] != json!("m-old")),
        "已下线模型不得出现在 models[] 中"
    );
    let text = view.to_string();
    for leaked in ["999999", "legacy-tag", "legacy-strength"] {
        assert!(
            !text.contains(leaked),
            "退役模型的画像/观测字段泄露了 {leaked}: {text}"
        );
    }
    let notices = view["notices"].as_array().expect("notices 应为数组");
    let retired = notices
        .iter()
        .find(|n| n["kind"] == json!("model_retired"))
        .expect("应有退役通知");
    assert_eq!(retired["model"], json!("m-old"));
    assert_eq!(retired["replacedBy"], json!(["m-active", "m-cloud"]));
    let keys: Vec<&str> = retired
        .as_object()
        .expect("通知为对象")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys.len(), 5, "退役通知只允许 5 个字段: {keys:?}");
    for forbidden in [
        "contextWindow",
        "vision",
        "capabilities",
        "state",
        "maxConcurrency",
    ] {
        assert!(
            retired.get(forbidden).is_none(),
            "退役通知不得带 {forbidden}"
        );
    }
    assert_eq!(view["catalogRevision"], json!(7));
}

#[test]
fn active_model_exposes_capabilities_and_concurrency_constraints() {
    let snap = snapshot();
    let eps = parse_endpoints(&snap);
    let catalog = parse_catalog(&snap);
    let view = models_view(&eps, &roles(), &catalog, &["ep-local".into()], &[]);
    let active = view["models"]
        .as_array()
        .and_then(|m| m.iter().find(|x| x["model"] == json!("m-active")))
        .expect("应有 active 模型 m-active");
    assert_eq!(active["endpointId"], json!("ep-local"));
    assert_eq!(active["local"], json!(true));
    assert_eq!(active["state"], json!("resident"));
    assert_eq!(
        active["contextWindow"],
        json!(131072),
        "策展覆盖优先于 /models 观测值"
    );
    assert_eq!(active["vision"], json!(false), "实测不可用时以覆盖值为准");
    assert_eq!(active["toolCalling"], json!(true));
    assert_eq!(active["reasoning"], json!(true));
    assert_eq!(active["reasoningEfforts"], json!(["low", "high"]));
    assert_eq!(
        active["maxConcurrency"],
        json!(4),
        "模型级并发上限优先于组缺省"
    );
    assert_eq!(active["exclusiveModel"], json!(true));
    assert_eq!(active["concurrencyGroup"], json!("group-a"));
    assert_eq!(
        active["capabilities"]["tags"],
        json!(["review", "narrow-edit"])
    );
    assert_eq!(active["capabilities"]["useCases"], json!(["代码审阅"]));
    assert_eq!(active["capabilities"]["strengths"], json!(["指令遵循好"]));
    assert_eq!(active["capabilities"]["limits"], json!(["长上下文退化"]));
    assert_eq!(active["recommendedRoles"], json!(["review"]));

    let cloud = view["models"]
        .as_array()
        .and_then(|m| m.iter().find(|x| x["model"] == json!("m-cloud")))
        .expect("应有 m-cloud");
    assert_eq!(
        cloud["maxConcurrency"],
        json!(2),
        "未声明时取端点组缺省并发"
    );
    assert_eq!(cloud["exclusiveModel"], json!(false));
    assert_eq!(cloud["contextWindow"], json!(8192));
}

#[test]
fn roles_report_resolution_and_policy_warnings() {
    let snap = snapshot();
    let eps = parse_endpoints(&snap);
    let catalog = parse_catalog(&snap);
    let view = models_view(&eps, &roles(), &catalog, &["ep-local".into()], &[]);
    let roles = view["roles"].as_array().expect("roles 应为数组");
    let by = |role: &str| {
        roles
            .iter()
            .find(|r| r["role"] == json!(role))
            .cloned()
            .unwrap_or(Value::Null)
    };
    assert_eq!(by("review")["resolved"], json!(true));
    assert_eq!(by("implement")["resolved"], json!(false));
    assert_eq!(by("implement")["reason"], json!("model_retired"));
    assert_eq!(
        by("implement")["replacedBy"],
        json!(["m-active", "m-cloud"])
    );
    assert_eq!(by("research")["reason"], json!("model_not_found"));
    assert_eq!(by("refactor")["reason"], json!("unbound"));
    let warnings = view["policyWarnings"]
        .as_array()
        .expect("policyWarnings 应为数组");
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().unwrap_or("").contains("implement")),
        "角色绑定到已下线模型应给策略告警: {warnings:?}"
    );
    assert_eq!(
        view["defaultRoute"],
        json!({"endpointId": "ep-local", "model": "m-active"})
    );
}

#[test]
fn visible_endpoints_filter_models_notices_and_default_route() {
    let snap = snapshot();
    let eps = parse_endpoints(&snap);
    let catalog = parse_catalog(&snap);
    let view = models_view(
        &eps,
        &roles(),
        &catalog,
        &["ep-local".into()],
        &["ep-cloud".to_string()],
    );
    let models = view["models"].as_array().expect("models 应为数组");
    assert_eq!(models.len(), 1, "不可见端点的模型必须隐藏");
    assert_eq!(models[0]["model"], json!("m-cloud"));
    assert_eq!(view["filtered"], json!(true));
    assert_eq!(
        view["defaultRoute"],
        Value::Null,
        "默认路由落在不可见端点时不返回"
    );
    assert_eq!(view["notices"], json!([]));
}

#[test]
fn empty_catalog_falls_back_to_endpoint_model_lists() {
    let snap = json!({
        "catalogRevision": 0,
        "endpoints": [
            {"id": "ep-local", "name": "本地", "models": ["m-active"], "is_default": true}
        ],
        "catalog": [],
        "gates": [],
        "notices": [],
        "defaultRoute": {"endpointId": "ep-local", "model": "m-active"}
    });
    let eps = parse_endpoints(&snap);
    let catalog = parse_catalog(&snap);
    let view = models_view(&eps, &[], &catalog, &["ep-local".into()], &[]);
    let models = view["models"].as_array().expect("models 应为数组");
    assert_eq!(models.len(), 1, "目录为空时退回端点行清单，保持旧库可用");
    assert_eq!(models[0]["model"], json!("m-active"));
    assert_eq!(models[0]["maxConcurrency"], json!(1));
}
