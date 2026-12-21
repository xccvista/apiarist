//! ModelManager 的目录对账、默认路由与严格解析（模型目录 ADR 0040）。
//!
//! 解析规则（内核 worker 与对外 Agent 服务共用同一份语义）：
//! 显式 `tasks[].model` → 角色绑定模型 → 父会话模型 → 默认路由。
//! 前三级只要「给了模型名」就必须命中 active 清单，否则报错（退役带替代列表），
//! **不再静默下落**；只有没给模型名时才走默认路由。

use anyhow::{anyhow, Result};
use std::collections::HashMap;

use crate::catalog::{
    CatalogEntry, CatalogNotice, CatalogProfile, EndpointGatePolicy, ReconcileOutcome,
};
use crate::config::ModelOverrideConfig;
use crate::provider::ModelDescriptor;
use crate::state::EndpointRow;

use super::ModelManager;

const DEFAULT_MODEL_KEY: &str = "models.defaultModel";
const GATE_POLICY_PREFIX: &str = "models.gate.";

impl ModelManager {
    /// 把配置里的模型覆盖项（画像、并发、退役声明）应用到目录并做对账。
    ///
    /// `discovered = Some(list)` 时以 `/models` 清单为全集（调用方保证非空）；
    /// `None` 表示发现失败：不按缺失退役，但仍应用画像更新与显式退役。
    pub fn reconcile(
        &self,
        endpoint_id: &str,
        discovered: Option<&[ModelDescriptor]>,
        overrides: &[ModelOverrideConfig],
    ) -> Result<ReconcileOutcome> {
        let mut profiles: HashMap<String, CatalogProfile> = HashMap::new();
        let mut retired: Vec<String> = Vec::new();
        for o in overrides {
            let name = o.name.trim();
            if name.is_empty() {
                continue;
            }
            if o.retired {
                retired.push(name.to_string());
            }
            profiles.insert(
                name.to_string(),
                CatalogProfile {
                    max_concurrency: o.max_concurrency,
                    context_window: o.context_window,
                    vision: o.vision,
                    tags: o.tags.clone(),
                    use_cases: o.use_cases.clone(),
                    strengths: o.strengths.clone(),
                    limits: o.limits.clone(),
                    recommended_roles: o.recommended_roles.clone(),
                    replaced_by: o.replaced_by.clone(),
                },
            );
        }
        self.store
            .reconcile_catalog(endpoint_id, discovered, &profiles, &retired)
    }

    /// 只按模型名对账（会话预检 / `model check` 拉到 `/models` 后的入口）。
    pub fn reconcile_descriptors(
        &self,
        endpoint_id: &str,
        discovered: &[ModelDescriptor],
    ) -> Result<ReconcileOutcome> {
        self.reconcile(endpoint_id, Some(discovered), &[])
    }

    pub fn catalog_entries(&self) -> Result<Vec<CatalogEntry>> {
        self.store.catalog_entries()
    }

    pub fn catalog_revision(&self) -> Result<i64> {
        self.store.catalog_revision()
    }

    pub fn catalog_changes(&self, since: Option<i64>, limit: i64) -> Result<Vec<CatalogNotice>> {
        self.store.catalog_changes(since, limit)
    }

    /// 显式配置的默认模型（`default_model`，存 settings；未配置 = None）。
    pub fn default_model(&self) -> Result<Option<String>> {
        Ok(self
            .store
            .settings_get(DEFAULT_MODEL_KEY)?
            .and_then(|v| v.as_str().map(str::to_string))
            .filter(|s| !s.trim().is_empty()))
    }

    pub fn set_default_model(&self, model: Option<&str>) -> Result<()> {
        let value = match model.map(str::trim).filter(|m| !m.is_empty()) {
            Some(m) => serde_json::json!(m),
            None => serde_json::Value::Null,
        };
        self.store.settings_set(DEFAULT_MODEL_KEY, &value)
    }

    /// 端点并发规则（组名 / 组内模型互斥 / 缺省并发上限），未配置时取保守默认。
    pub fn endpoint_gate_policy(&self, endpoint_id: &str) -> Result<EndpointGatePolicy> {
        let key = format!("{GATE_POLICY_PREFIX}{endpoint_id}");
        Ok(self
            .store
            .settings_get(&key)?
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_else(|| EndpointGatePolicy::for_endpoint(endpoint_id)))
    }

    pub fn set_endpoint_gate_policy(
        &self,
        endpoint_id: &str,
        policy: &EndpointGatePolicy,
    ) -> Result<()> {
        self.store.settings_set(
            &format!("{GATE_POLICY_PREFIX}{endpoint_id}"),
            &serde_json::to_value(policy)?,
        )
    }

    /// 模型名对应的退役替代列表；模型不在任何退役条目里返回 `None`。
    pub fn retired_replacement(&self, model: &str) -> Result<Option<Vec<String>>> {
        let entries = self.store.catalog_entries()?;
        let retired: Vec<&CatalogEntry> = entries
            .iter()
            .filter(|e| e.model == model && !e.is_active())
            .collect();
        if retired.is_empty() {
            return Ok(None);
        }
        let mut replaced: Vec<String> = Vec::new();
        for entry in retired {
            for r in &entry.profile.replaced_by {
                if !replaced.contains(r) {
                    replaced.push(r.clone());
                }
            }
        }
        Ok(Some(replaced))
    }

    /// 不带细节的错误文案：退役给出替代列表，未知给出未找到。
    fn unavailable(&self, name: &str) -> String {
        match self.retired_replacement(name) {
            Ok(Some(replaced)) if !replaced.is_empty() => {
                format!("模型 {name} 已下线（替代：{}）", replaced.join(", "))
            }
            Ok(Some(_)) => format!("模型 {name} 已下线"),
            _ => format!("模型 {name} 不在任何端点的可用清单内"),
        }
    }

    /// 严格解析一个给定模型名：必须命中某端点的 active 清单（同名时默认端点优先）。
    pub fn resolve_explicit(
        &self,
        endpoints: &[EndpointRow],
        name: &str,
    ) -> Result<(EndpointRow, String)> {
        let name = name.trim();
        let hit = endpoints
            .iter()
            .filter(|e| e.models.iter().any(|m| m == name))
            .max_by_key(|e| e.is_default)
            .cloned();
        match hit {
            Some(ep) => Ok((ep, name.to_string())),
            None => Err(anyhow!("{}", self.unavailable(name))),
        }
    }

    /// 默认路由：显式 `default_model` 优先；未配置时取默认端点的首个可用模型。
    /// 配置了但不可用 / 默认端点没有可用模型都直接报错，不再用占位符蒙混。
    pub fn resolve_default(&self, endpoints: &[EndpointRow]) -> Result<(EndpointRow, String)> {
        if let Some(model) = self.default_model()? {
            return self
                .resolve_explicit(endpoints, &model)
                .map_err(|e| anyhow!("默认模型不可用：{e}"));
        }
        let ep = endpoints
            .iter()
            .find(|e| e.is_default)
            .cloned()
            .ok_or_else(|| anyhow!("未配置默认模型端点，worker 无法执行"))?;
        let model = ep
            .models
            .first()
            .cloned()
            .ok_or_else(|| anyhow!("默认端点 {} 没有可用模型（清单为空）", ep.id))?;
        Ok((ep, model))
    }

    /// 当前默认路由快照（对外 `defaultRoute` 字段与预览用）；无可用路由返回 `None`。
    pub fn default_route(&self) -> Result<Option<(String, String)>> {
        let endpoints = self.store.list_endpoints()?;
        Ok(self
            .resolve_default(&endpoints)
            .ok()
            .map(|(ep, model)| (ep.id, model)))
    }

    /// `_apiarist/model/list` 的完整负载：端点行（旧字段）+ 目录快照 + 修订号 + 通知 + 默认路由。
    /// 旧调用方只读 `endpoints` 不受影响；agent_service 从这里取目录与退役信息。
    pub fn catalog_snapshot_json(&self, since: Option<i64>) -> Result<serde_json::Value> {
        let endpoints = self.store.list_endpoints()?;
        let catalog = self.store.catalog_entries()?;
        let revision = self.store.catalog_revision()?;
        let notices = self.store.catalog_changes(since, 100)?;
        let default_route = self
            .resolve_default(&endpoints)
            .ok()
            .map(|(ep, model)| serde_json::json!({ "endpointId": ep.id, "model": model }));
        let mut gates: Vec<serde_json::Value> = Vec::with_capacity(endpoints.len());
        for ep in &endpoints {
            let policy = match self.endpoint_gate_policy(&ep.id) {
                Ok(p) => p,
                Err(_) => EndpointGatePolicy::for_endpoint(&ep.id),
            };
            gates.push(serde_json::json!({
                "endpointId": ep.id,
                "concurrencyGroup": policy.concurrency_group,
                "exclusiveModel": policy.exclusive_model,
                "defaultMaxConcurrency": policy.default_max_concurrency,
            }));
        }
        Ok(serde_json::json!({
            "endpoints": endpoints,
            "catalogRevision": revision,
            "catalog": catalog,
            "gates": gates,
            "defaultRoute": default_route,
            "notices": notices,
        }))
    }
}
