//! 对外模型视图投影：active 画像/并发约束、角色解析、通知与策略告警（见 inspect_catalog 解析层）。

use serde_json::{json, Value};
use std::collections::{BTreeMap, HashSet};

use super::inspect::{EndpointInfo, RoleInfo};
use super::inspect_catalog::{CatalogInfo, CatalogItem, GateInfo};

/// 退役模型 → 替代模型列表（同名跨端点合并，去重保序）。
fn retired_replacements(catalog: &CatalogInfo) -> BTreeMap<&str, Vec<String>> {
    let mut out: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for e in catalog.entries.iter().filter(|e| !e.active) {
        let slot = out.entry(e.model.as_str()).or_default();
        for r in &e.replaced_by {
            if !slot.contains(r) {
                slot.push(r.clone());
            }
        }
    }
    out
}

/// 一个 active 模型的对外投影。
fn model_view(
    endpoint_id: &str,
    model: &str,
    item: Option<&CatalogItem>,
    gate: Option<&GateInfo>,
    local: bool,
) -> Value {
    let default_limit = gate.map(|g| g.default_max_concurrency).unwrap_or(1).max(1);
    let max_concurrency = item
        .and_then(|i| i.max_concurrency)
        .unwrap_or(default_limit)
        .max(1);
    let context_window = item.and_then(|i| i.context_window.or(i.meta_context_window));
    let vision = item.and_then(|i| i.vision.or(i.meta_vision));
    let (tags, use_cases, strengths, limits, roles) = match item {
        Some(i) => (
            i.tags.clone(),
            i.use_cases.clone(),
            i.strengths.clone(),
            i.limits.clone(),
            i.recommended_roles.clone(),
        ),
        None => (vec![], vec![], vec![], vec![], vec![]),
    };
    json!({
        "endpointId": endpoint_id,
        "model": model,
        "local": local,
        "state": item.and_then(|i| i.state.clone()),
        "contextWindow": context_window,
        "vision": vision,
        "toolCalling": item.and_then(|i| i.tool_calling),
        "reasoning": item.and_then(|i| i.reasoning),
        "reasoningEfforts": item.map(|i| i.reasoning_efforts.clone()).unwrap_or_default(),
        "maxConcurrency": max_concurrency,
        "exclusiveModel": gate.map(|g| g.exclusive_model).unwrap_or(false),
        "concurrencyGroup": gate.map(|g| g.concurrency_group.clone()),
        "capabilities": {
            "tags": tags,
            "useCases": use_cases,
            "strengths": strengths,
            "limits": limits,
        },
        "recommendedRoles": roles,
    })
}

fn role_views(
    roles: &[RoleInfo],
    active: &HashSet<&str>,
    retired: &BTreeMap<&str, Vec<String>>,
) -> (Vec<Value>, Vec<String>) {
    let mut views = Vec::with_capacity(roles.len());
    let mut warnings = Vec::new();
    for r in roles {
        let bound = r.model.trim();
        if bound.is_empty() {
            views.push(
                json!({ "role": r.role, "model": "", "resolved": false, "reason": "unbound" }),
            );
            continue;
        }
        if active.contains(bound) {
            views.push(json!({ "role": r.role, "model": bound, "resolved": true }));
        } else if let Some(replaced) = retired.get(bound) {
            views.push(json!({
                "role": r.role, "model": bound, "resolved": false,
                "reason": "model_retired", "replacedBy": replaced,
            }));
            warnings.push(format!(
                "角色 {} 绑定的模型 {bound} 已下线（替代：{}），请重新绑定",
                r.role,
                replaced.join(", ")
            ));
        } else {
            views.push(json!({ "role": r.role, "model": bound, "resolved": false, "reason": "model_not_found" }));
            warnings.push(format!(
                "角色 {} 绑定的模型 {bound} 不在当前可用清单内",
                r.role
            ));
        }
    }
    (views, warnings)
}

pub(super) fn models_view(
    endpoints: &[EndpointInfo],
    roles: &[RoleInfo],
    catalog: &CatalogInfo,
    local_ids: &[String],
    visible_ids: &[String],
) -> Value {
    let is_local = |id: &str| local_ids.iter().any(|l| l == id);
    let visible = |id: &str| visible_ids.is_empty() || visible_ids.iter().any(|v| v == id);
    let visible_endpoints: Vec<&EndpointInfo> =
        endpoints.iter().filter(|e| visible(&e.id)).collect();
    let endpoint_items: Vec<Value> = visible_endpoints
        .iter()
        .map(|e| {
            json!({
                "endpointId": e.id,
                "name": e.name,
                "models": e.models,
                "isDefault": e.is_default,
                "local": is_local(&e.id),
            })
        })
        .collect();
    let default = visible_endpoints.iter().find(|e| e.is_default);
    let local_only_ready = default.is_some_and(|e| is_local(&e.id));

    // active 模型集合：目录里有条目就信目录（已剔除退役），否则退回端点行的旧清单。
    let active_catalog: Vec<&CatalogItem> = catalog
        .entries
        .iter()
        .filter(|e| e.active && visible(&e.endpoint_id))
        .collect();
    let mut models: Vec<Value> = Vec::new();
    if catalog.entries.is_empty() {
        for e in &visible_endpoints {
            for m in &e.models {
                models.push(model_view(
                    &e.id,
                    m,
                    None,
                    catalog.gates.get(&e.id),
                    is_local(&e.id),
                ));
            }
        }
    } else {
        for item in &active_catalog {
            models.push(model_view(
                &item.endpoint_id,
                &item.model,
                Some(item),
                catalog.gates.get(&item.endpoint_id),
                is_local(&item.endpoint_id),
            ));
        }
    }

    let active_names: HashSet<&str> = if catalog.entries.is_empty() {
        endpoints
            .iter()
            .flat_map(|e| e.models.iter().map(String::as_str))
            .collect()
    } else {
        catalog
            .entries
            .iter()
            .filter(|e| e.active)
            .map(|e| e.model.as_str())
            .collect()
    };
    let retired = retired_replacements(catalog);
    let (role_items, mut warnings) = role_views(roles, &active_names, &retired);
    if catalog.default_route.is_none() {
        warnings.push(
            "内核当前没有可用的默认路由（未配置默认端点、默认端点无可用模型或默认模型不可用）"
                .to_string(),
        );
    }
    if let Some(d) = default {
        if !is_local(&d.id) {
            warnings.push(format!(
                "默认端点 {} 未被策略标记为本地，localOnly 任务会被拒绝",
                d.id
            ));
        }
    }
    let notices: Vec<Value> = catalog
        .notices
        .iter()
        .filter(|n| visible(&n.endpoint_id))
        .map(|n| {
            let mut v = json!({
                "revision": n.revision,
                "kind": n.kind,
                "endpointId": n.endpoint_id,
                "model": n.model,
            });
            if !n.replaced_by.is_empty() {
                v["replacedBy"] = json!(n.replaced_by);
            }
            v
        })
        .collect();
    let default_route = catalog.default_route.as_ref().and_then(|(ep, model)| {
        if visible(ep) {
            Some(json!({ "endpointId": ep, "model": model }))
        } else {
            None
        }
    });
    json!({
        "endpoints": endpoint_items,
        "defaultEndpointId": default.map(|e| e.id.clone()),
        "localOnlyReady": local_only_ready,
        "filtered": !visible_ids.is_empty(),
        "catalogRevision": catalog.revision,
        "models": models,
        "roles": role_items,
        "defaultRoute": default_route,
        "notices": notices,
        "policyWarnings": warnings,
    })
}
