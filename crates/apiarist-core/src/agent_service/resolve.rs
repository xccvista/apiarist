//! 任务模型解析：复刻内核 `worker/backend.rs` 的精确解析链，用于提交前预判与 localOnly 边界。

use super::error::ServiceError;
use super::inspect::{parse_endpoints, parse_roles, EndpointInfo, RoleInfo};
use super::service::AgentService;
use serde_json::json;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ResolvedModel {
    pub endpoint_id: String,
    pub model: String,
}

impl AgentService {
    pub(super) async fn load_routing(
        &mut self,
    ) -> Result<(Vec<EndpointInfo>, Vec<RoleInfo>), ServiceError> {
        let endpoints = self.rpc("_apiarist/model/list", json!({})).await?;
        let roles = self.rpc("orchestration/roles/get", json!({})).await?;
        Ok((parse_endpoints(&endpoints), parse_roles(&roles)))
    }

    /// 按内核完全相同的优先级解析 `(endpoint, model)`：
    /// 任务指定模型 → 角色绑定模型 → 默认端点首模型。
    /// 显式指定但找不到时返回 `MODEL_NOT_FOUND`，不静默回落到其它端点。
    pub(super) fn resolve_task_model(
        endpoints: &[EndpointInfo],
        roles: &[RoleInfo],
        explicit_model: Option<&str>,
        role: Option<&str>,
    ) -> Result<ResolvedModel, ServiceError> {
        if let Some(name) = explicit_model.map(str::trim).filter(|m| !m.is_empty()) {
            return pick_named(endpoints, name)
                .map(|ep| ResolvedModel {
                    endpoint_id: ep.id.clone(),
                    model: name.to_string(),
                })
                .ok_or_else(|| {
                    ServiceError::new(
                        "MODEL_NOT_FOUND",
                        format!("模型未出现在任何已配置端点: {name}"),
                    )
                });
        }
        if let Some(role_name) = role.map(str::trim).filter(|r| !r.is_empty()) {
            let entry = roles
                .iter()
                .find(|r| r.role == role_name)
                .ok_or_else(|| ServiceError::invalid(format!("未知角色绑定: {role_name}")))?;
            let bound = entry.model.trim();
            if !bound.is_empty() {
                return pick_named(endpoints, bound)
                    .map(|ep| ResolvedModel {
                        endpoint_id: ep.id.clone(),
                        model: bound.to_string(),
                    })
                    .ok_or_else(|| {
                        ServiceError::new(
                            "MODEL_NOT_FOUND",
                            format!("角色 {role_name} 绑定的模型未出现在任何端点: {bound}"),
                        )
                    });
            }
        }
        let default = endpoints
            .iter()
            .find(|e| e.is_default)
            .ok_or_else(|| ServiceError::new("MODEL_NOT_FOUND", "内核未配置默认模型端点"))?;
        let model = default
            .models
            .first()
            .cloned()
            .unwrap_or_else(|| "default".to_string());
        Ok(ResolvedModel {
            endpoint_id: default.id.clone(),
            model,
        })
    }

    /// 非 llm 任务显式指定的模型：能找到端点就纳入 localOnly 校验。
    pub(super) fn resolve_bound_model(
        endpoints: &[EndpointInfo],
        model: Option<&str>,
    ) -> Result<Option<ResolvedModel>, ServiceError> {
        let Some(name) = model.map(str::trim).filter(|m| !m.is_empty()) else {
            return Ok(None);
        };
        Ok(pick_named(endpoints, name).map(|ep| ResolvedModel {
            endpoint_id: ep.id.clone(),
            model: name.to_string(),
        }))
    }

    /// 非 llm 任务（command / human）的核对模型预判。
    ///
    /// 内核 `resolve_for` 对这类任务仍会走「角色绑定 → 父会话 → 默认端点」，所以角色绑定
    /// 指向远端时，localOnly 会在语义核对阶段泄露到云端。这里只返回「确实绑定且能找到」
    /// 的模型：角色未知或模型缺失时内核会继续下落到默认端点，由默认端点的本地校验兜住。
    pub(super) fn resolve_bound_role(
        endpoints: &[EndpointInfo],
        roles: &[RoleInfo],
        role: Option<&str>,
    ) -> Result<Option<ResolvedModel>, ServiceError> {
        let Some(role_name) = role.map(str::trim).filter(|r| !r.is_empty()) else {
            return Ok(None);
        };
        let Some(entry) = roles.iter().find(|r| r.role == role_name) else {
            return Ok(None);
        };
        let bound = entry.model.trim();
        if bound.is_empty() {
            return Ok(None);
        }
        Ok(pick_named(endpoints, bound).map(|ep| ResolvedModel {
            endpoint_id: ep.id.clone(),
            model: bound.to_string(),
        }))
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

/// 与内核 `pick_named` 同语义：包含该模型名的端点中取默认端点（`max_by_key` 取最后最大值）。
pub(super) fn pick_named<'a>(
    endpoints: &'a [EndpointInfo],
    name: &str,
) -> Option<&'a EndpointInfo> {
    endpoints
        .iter()
        .filter(|e| e.models.iter().any(|m| m == name))
        .max_by_key(|e| e.is_default)
}
