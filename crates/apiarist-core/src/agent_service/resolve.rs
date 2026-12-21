//! 任务模型解析：与内核 `worker/backend.rs` 的严格解析链同语义（模型目录 ADR 0040），
//! 用于提交前预判、localOnly 边界与退役模型拒绝。
//!
//! 规则：显式 `tasks[].model` → 角色绑定模型 → 默认路由（内核 `defaultRoute`）。
//! 只要写了模型名就必须命中当前可用清单：已下线返回 `MODEL_RETIRED`（附 `replacedBy`），
//! 未知返回 `MODEL_NOT_FOUND`；**不再静默回落到默认端点首模型**。

use super::error::ServiceError;
use super::inspect::{parse_endpoints, parse_roles, EndpointInfo, RoleInfo};
use super::inspect_catalog::{parse_catalog, CatalogInfo};
use super::service::AgentService;
use serde_json::json;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ResolvedModel {
    pub endpoint_id: String,
    pub model: String,
}

/// 一次路由快照：端点、角色绑定、模型目录与默认路由。
pub(super) struct Routing {
    pub endpoints: Vec<EndpointInfo>,
    pub roles: Vec<RoleInfo>,
    pub catalog: CatalogInfo,
}

impl AgentService {
    pub(super) async fn load_routing(&mut self) -> Result<Routing, ServiceError> {
        let endpoints = self.rpc("_apiarist/model/list", json!({})).await?;
        let roles = self.rpc("orchestration/roles/get", json!({})).await?;
        Ok(Routing {
            endpoints: parse_endpoints(&endpoints),
            roles: parse_roles(&roles),
            catalog: parse_catalog(&endpoints),
        })
    }

    /// 按内核完全相同的优先级解析 `(endpoint, model)`：
    /// 任务指定模型 → 角色绑定模型 → 默认路由。指定/绑定但不可用时显式失败。
    pub(super) fn resolve_task_model(
        routing: &Routing,
        explicit_model: Option<&str>,
        role: Option<&str>,
    ) -> Result<ResolvedModel, ServiceError> {
        if let Some(name) = explicit_model.map(str::trim).filter(|m| !m.is_empty()) {
            return resolve_named(&routing.endpoints, &routing.catalog, name, "任务指定的");
        }
        if let Some(role_name) = role.map(str::trim).filter(|r| !r.is_empty()) {
            let entry = routing
                .roles
                .iter()
                .find(|r| r.role == role_name)
                .ok_or_else(|| ServiceError::invalid(format!("未知角色绑定: {role_name}")))?;
            let bound = entry.model.trim();
            if !bound.is_empty() {
                let context = format!("角色 {role_name} 绑定的");
                return resolve_named(&routing.endpoints, &routing.catalog, bound, &context);
            }
        }
        let Some((endpoint_id, model)) = routing.catalog.default_route.clone() else {
            return Err(ServiceError::new(
                "MODEL_NOT_FOUND",
                "内核未配置可用的默认模型路由（默认端点无可用模型、未配置默认端点或 default_model 不可用）",
            ));
        };
        Ok(ResolvedModel { endpoint_id, model })
    }

    /// 非 llm 任务显式指定的模型：给了名字就必须能找到，否则同样报错（内核也会报错）。
    pub(super) fn resolve_bound_model(
        routing: &Routing,
        model: Option<&str>,
    ) -> Result<Option<ResolvedModel>, ServiceError> {
        let Some(name) = model.map(str::trim).filter(|m| !m.is_empty()) else {
            return Ok(None);
        };
        resolve_named(&routing.endpoints, &routing.catalog, name, "任务指定的").map(Some)
    }

    /// 非 llm 任务（command / human）的核对模型预判：角色绑定非空时严格解析，
    /// 角色未知或未绑定模型返回 `None`（由内核走默认路由，localOnly 由默认端点校验兜住）。
    pub(super) fn resolve_bound_role(
        routing: &Routing,
        role: Option<&str>,
    ) -> Result<Option<ResolvedModel>, ServiceError> {
        let Some(role_name) = role.map(str::trim).filter(|r| !r.is_empty()) else {
            return Ok(None);
        };
        let Some(entry) = routing.roles.iter().find(|r| r.role == role_name) else {
            return Ok(None);
        };
        let bound = entry.model.trim();
        if bound.is_empty() {
            return Ok(None);
        }
        let context = format!("角色 {role_name} 绑定的");
        resolve_named(&routing.endpoints, &routing.catalog, bound, &context).map(Some)
    }

    /// localOnly 预检：任一任务解析到非本地端点、或默认端点（窗口核对路径）非本地即拒绝。
    pub(super) fn ensure_local_only(
        config: &super::config::ServiceConfig,
        endpoints: &[EndpointInfo],
        llm_resolutions: &[ResolvedModel],
    ) -> Result<(), ServiceError> {
        let default = endpoints
            .iter()
            .find(|e| e.is_default)
            .ok_or_else(|| ServiceError::new("MODEL_NOT_FOUND", "内核未配置默认模型端点"))?;
        if !config.endpoint_is_local(&default.id) {
            return Err(ServiceError::new(
                "MODEL_NOT_LOCAL",
                format!(
                    "默认端点 {} 未被策略标记为本地；localOnly 任务的窗口核对可能回落到该端点，已拒绝",
                    default.id
                ),
            ));
        }
        for resolved in llm_resolutions {
            if !config.endpoint_is_local(&resolved.endpoint_id) {
                return Err(ServiceError::new(
                    "MODEL_NOT_LOCAL",
                    format!(
                        "任务模型解析到非本地端点 {}，localOnly 要求全部使用本地端点，已拒绝",
                        resolved.endpoint_id
                    ),
                ));
            }
        }
        Ok(())
    }
}

fn resolve_named(
    endpoints: &[EndpointInfo],
    catalog: &CatalogInfo,
    name: &str,
    context: &str,
) -> Result<ResolvedModel, ServiceError> {
    match pick_named(endpoints, name) {
        Some(ep) => Ok(ResolvedModel {
            endpoint_id: ep.id.clone(),
            model: name.to_string(),
        }),
        None => Err(named_error(catalog, name, context)),
    }
}

fn named_error(catalog: &CatalogInfo, name: &str, context: &str) -> ServiceError {
    let mut retired = false;
    let mut replaced: Vec<String> = Vec::new();
    for e in catalog
        .entries
        .iter()
        .filter(|e| !e.active && e.model == name)
    {
        retired = true;
        for r in &e.replaced_by {
            if !replaced.contains(r) {
                replaced.push(r.clone());
            }
        }
    }
    if retired {
        let hint = if replaced.is_empty() {
            "已下线".to_string()
        } else {
            format!("已下线（替代：{}）", replaced.join(", "))
        };
        return ServiceError::new(
            "MODEL_RETIRED",
            format!("{context}模型 {name} {hint}，请改用当前可用模型"),
        )
        .with_details(json!({ "model": name, "replacedBy": replaced }));
    }
    ServiceError::new(
        "MODEL_NOT_FOUND",
        format!("{context}模型未出现在任何已配置端点: {name}"),
    )
}

/// 与内核同语义：包含该模型名的端点中取默认端点（`max_by_key` 取最后最大值）。
pub(super) fn pick_named<'a>(
    endpoints: &'a [EndpointInfo],
    name: &str,
) -> Option<&'a EndpointInfo> {
    endpoints
        .iter()
        .filter(|e| e.models.iter().any(|m| m == name))
        .max_by_key(|e| e.is_default)
}
