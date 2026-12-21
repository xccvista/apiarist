//! 模型目录：内核里「有哪些模型、什么状态、有什么能力/画像/并发约束」的唯一真相源。
//!
//! - 条目粒度是 `(endpoint_id, model)`：同名模型挂在不同端点上是两条独立条目；
//! - `meta` 是观测事实（来自 `/models` 与 `/props` 探测，不含部署内部信息）；
//! - `profile` 是仓库外 `apiarist.toml` 维护的策展画像与并发约束，原样暴露给外部 Agent；
//! - 退役（retired）条目保留在目录里做审计与「已下线」判定，但**不进入**对外模型清单，
//!   除名称与 `replaced_by` 外不对外返回任何字段。

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::provider::ModelDescriptor;

pub const STATUS_ACTIVE: &str = "active";
pub const STATUS_RETIRED: &str = "retired";

pub const CHANGE_ADDED: &str = "model_added";
pub const CHANGE_RETIRED: &str = "model_retired";
pub const CHANGE_CHANGED: &str = "model_changed";

/// 模型级观测事实（来自 `/models`；字段缺失即 `None`，不猜）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelMeta {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vision: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calling: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reasoning: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasoning_efforts: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
}

impl ModelMeta {
    pub fn from_descriptor(d: &ModelDescriptor) -> Self {
        Self {
            context_window: d.context_window,
            vision: d.vision,
            tool_calling: d.tool_calling,
            reasoning: d.reasoning,
            reasoning_efforts: d.reasoning_efforts.clone(),
            state: d.state.clone(),
        }
    }
}

/// 模型级策展画像与约束（`apiarist.toml` `[[provider.model]]`）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogProfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_concurrency: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vision: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub use_cases: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub strengths: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub limits: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub recommended_roles: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaced_by: Vec<String>,
}

impl CatalogProfile {
    /// 有效上下文窗口：策展覆盖优先于 `/models` 观测值。
    pub fn effective_context_window(&self, meta: &ModelMeta) -> Option<u32> {
        self.context_window.or(meta.context_window)
    }

    /// 有效视觉能力：策展覆盖优先于 `/models` 观测值（实测不可用时由操作员改 false）。
    pub fn effective_vision(&self, meta: &ModelMeta) -> Option<bool> {
        self.vision.or(meta.vision)
    }
}

/// 目录条目（存储行 + 领域视图）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogEntry {
    pub endpoint_id: String,
    pub model: String,
    pub status: String,
    #[serde(default)]
    pub meta: ModelMeta,
    #[serde(default)]
    pub profile: CatalogProfile,
    #[serde(default)]
    pub first_seen: String,
    #[serde(default)]
    pub last_seen: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired_at: Option<String>,
}

impl CatalogEntry {
    pub fn is_active(&self) -> bool {
        self.status == STATUS_ACTIVE
    }
}

/// 目录变更通知（对外只给名称与替代指针，不带任何能力画像字段）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogNotice {
    pub revision: i64,
    pub kind: String,
    pub endpoint_id: String,
    pub model: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub replaced_by: Vec<String>,
}

/// 一次对账的结果摘要（日志与测试用）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReconcileOutcome {
    pub revision: i64,
    pub added: Vec<String>,
    pub retired: Vec<String>,
    pub changed: Vec<String>,
}

impl ReconcileOutcome {
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.retired.is_empty() && self.changed.is_empty()
    }
}

/// 端点级并发规则（组名、组内模型互斥、未声明模型并发上限时的缺省值）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndpointGatePolicy {
    pub concurrency_group: String,
    pub exclusive_model: bool,
    pub default_max_concurrency: usize,
}

impl EndpointGatePolicy {
    pub fn for_endpoint(endpoint_id: &str) -> Self {
        Self {
            concurrency_group: endpoint_id.to_string(),
            exclusive_model: false,
            default_max_concurrency: 1,
        }
    }
}

/// 把端点下的目录条目按模型名索引（快查与对外投影用）。
pub fn index_by_model(entries: &[CatalogEntry]) -> BTreeMap<&str, &CatalogEntry> {
    entries.iter().map(|e| (e.model.as_str(), e)).collect()
}
