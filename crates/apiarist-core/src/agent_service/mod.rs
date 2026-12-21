//! 对外 Agent 服务：协议无关的薄服务层 + 本地 MCP stdio 适配。
//!
//! 定位（ADR 0024）：
//! - 只通过既有 loopback JSON-RPC 访问内核，不改内核 RPC / 数据模型；
//! - 外部调用者身份来自本地受信配置（`callerId`），不从工具参数读取；
//! - 默认拒绝：未列入白名单的项目、未开启的能力一律拒绝；
//! - 受信策略文件位于仓库外，由操作员维护，不向外部暴露内核 token。
//!
//! 模块分工：
//! - `config`：策略配置（项目 / 能力 / 模型 / 知识授权）及校验；
//! - `error`：稳定错误码与 JSON 错误信封；
//! - `idempotency`：适配层持久化幂等日志（不写内核 SQLite）；
//! - `schemas`：MCP 工具清单与输入 Schema；
//! - `service`：`AgentService`、RPC 包装与工具分发；
//! - `workflow`：任务提交、模型解析与 localOnly 校验、取消 / 重试；
//! - `queries`：项目、模型、任务状态 / 结果与事件查询；
//! - `knowledge`：外部知识投影查询与候选提交；
//! - `inspect`：输出归一化（脱敏、截断与字组装）。

mod ask_shape;
mod config;
mod control;
mod error;
mod events_assemble;
mod events_model;
mod idempotency;
mod idempotency_claim;
mod idempotency_hash;
mod idempotency_write;
mod input;
mod inspect;
mod inspect_catalog;
mod inspect_catalog_view;
mod inspect_events;
mod inspect_output;
mod journal_ops;
mod knowledge;
mod knowledge_grant;
mod knowledge_propose;
mod knowledge_propose_recover;
mod queries;
mod queries_events;
mod resolve;
mod schemas;
mod service;
mod workflow;
mod workflow_grant;
mod workflow_parse;
mod workflow_receipt;
mod workflow_recover;
mod workflow_scope;

#[cfg(test)]
mod tests;

pub use config::{
    ExternalSpec, KnowledgeConfig, KnowledgeGrantDef, ModelsConfig, PolicyConfig, ServiceConfig,
};
pub use error::ServiceError;
pub use schemas::{enabled_tool_specs, tool_specs, Capability, ToolSpec};
pub use service::AgentService;

/// 解析配置文件路径：显式参数 → `APIARIST_AGENT_SERVICE_CONFIG` → 数据目录默认。
pub fn resolve_config_path(explicit: Option<&str>) -> anyhow::Result<std::path::PathBuf> {
    if let Some(path) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(std::path::PathBuf::from(path));
    }
    if let Ok(path) = std::env::var("APIARIST_AGENT_SERVICE_CONFIG") {
        let path = path.trim();
        if !path.is_empty() {
            return Ok(std::path::PathBuf::from(path));
        }
    }
    Ok(crate::paths::data_dir().join("agent-service.toml"))
}

/// 读取并校验策略配置。文件缺失时给出可操作的错误，不做静默放宽。
pub fn load_config(explicit: Option<&str>) -> anyhow::Result<ServiceConfig> {
    let path = resolve_config_path(explicit)?;
    ServiceConfig::load(&path)
}
