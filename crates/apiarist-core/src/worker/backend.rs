//! worker：后端抽象与 LLM 实现骨架。

use crate::agent::AgentRuntime;
use crate::state::{ScopeRow, TaskRow};

use anyhow::{anyhow, Result};

use futures_util::future::BoxFuture;

use serde_json::Value;

use std::sync::Arc;

use super::*;

/// 编排器依赖的最小 worker 接口；测试可注入假后端。
pub trait WorkerBackend: Send + Sync {
    fn available(&self) -> bool;
    /// 该任务能否派发执行：默认与 `available()` 一致；路由后端覆写为
    /// 「command 子任务不依赖模型配置」。
    fn can_execute(&self, task: &TaskRow) -> bool {
        let _ = task;
        self.available()
    }
    fn execute<'a>(
        &'a self,
        task: &'a TaskRow,
        scope: &'a ScopeRow,
        ctx: ExecCtx<'a>,
    ) -> BoxFuture<'a, Result<WorkOutcome>>;
    fn verify<'a>(
        &'a self,
        task: &'a TaskRow,
        scope: &'a ScopeRow,
    ) -> BoxFuture<'a, Result<VerifyOutcome>>;
    /// 合并窗口级单次核对：一次调用覆盖窗口内全部事件。
    fn verify_window<'a>(&'a self, batch: &'a WindowBatch) -> BoxFuture<'a, Result<WindowOutcome>>;
}

/// 编排 LLM 后端：任务路由、角色 prompt 与执行入口。
///
/// 执行依赖全部来自 [`AgentRuntime`]（D2）——它同时被主会话持有，于是「跑一轮 agent」
/// 需要的状态库 / 模型管理器 / 审批 broker / MCP / 端点缓存只有一份真相。此前这里
/// 各持一份，worker 侧只能每次现调 `tool_profile::detect` 重新探测端点能力，
/// 主会话走缓存：同一个端点被两条路径用两种成本对待。
pub struct LlmWorker {
    pub(crate) rt: Arc<AgentRuntime>,
}

impl LlmWorker {
    pub fn new(rt: Arc<AgentRuntime>) -> Self {
        Self { rt }
    }

    /// 按链解析执行端点与模型名（台账 D5）：任务指定模型 → 角色绑定模型 →
    /// 父会话模型 → 默认端点首个模型。指定了模型名但所有端点清单都找不到时
    /// warn 并继续下探，不报错；一路落空且无默认端点才报错。
    pub(crate) fn resolve_for(
        &self,
        task: &TaskRow,
    ) -> Result<(crate::state::EndpointRow, String)> {
        let endpoints = self.rt.models.list()?;
        if let Some(hit) = pick_named(&endpoints, task.model.as_deref(), "任务指定") {
            return Ok(hit);
        }
        if let Some(role) = task
            .role
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
        {
            if let Some(entry) = crate::settings_roles::find(&self.rt.store, role) {
                let bound = entry.get("model").and_then(Value::as_str);
                if let Some(hit) = pick_named(&endpoints, bound, &format!("角色 {role} 绑定")) {
                    return Ok(hit);
                }
            }
        }
        // 父会话模型：orch_create 不再预拷会话模型进 task.model，未显式指定模型
        // 且未命中角色绑定的工具任务也落到这一级；无父会话的 RPC 创建面同样兜底。
        if let Some(id) = task.parent_session_id.as_deref() {
            let session = self.rt.store.get_session(id).unwrap_or_else(|e| {
                eprintln!("父会话 {id} 读取失败，跳过会话模型档: {e}");
                None
            });
            if let Some(hit) = pick_named(
                &endpoints,
                session.as_ref().and_then(|s| s.model.as_deref()),
                "父会话",
            ) {
                return Ok(hit);
            }
        }
        pick_default(&endpoints)
    }

    /// 无任务场景（窗口核对）的默认端点解析。
    pub(crate) fn resolve_default(&self) -> Result<(crate::state::EndpointRow, String)> {
        pick_default(&self.rt.models.list()?)
    }

    /// 角色 prompt（D5）：task.role 绑定条目的 prompt 字段；
    /// 未绑定 / 缺字段 / 空串返回 None。
    pub(crate) fn role_prompt_for(&self, task: &TaskRow) -> Option<String> {
        let role = task
            .role
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())?;
        let entry = crate::settings_roles::find(&self.rt.store, role)?;
        entry
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(str::to_string)
    }
}

/// 在端点清单里找包含指定模型名的端点（多个命中时默认端点优先）。
/// 名字为空直接 None；指定了名字但找不到时 warn 并返回 None，由调用方继续下探。
fn pick_named(
    endpoints: &[crate::state::EndpointRow],
    model: Option<&str>,
    source: &str,
) -> Option<(crate::state::EndpointRow, String)> {
    let name = model.map(str::trim).filter(|m| !m.is_empty())?;
    let ep = endpoints
        .iter()
        .filter(|e| e.models.iter().any(|m| m == name))
        .max_by_key(|e| e.is_default)
        .cloned();
    match ep {
        Some(ep) => Some((ep, name.to_string())),
        None => {
            eprintln!("角色路由：{source}的模型 {name} 未在任何端点清单中找到，继续向下回落");
            None
        }
    }
}

/// 链尾兜底：默认端点的首个模型；未配置默认端点时报错。
fn pick_default(
    endpoints: &[crate::state::EndpointRow],
) -> Result<(crate::state::EndpointRow, String)> {
    let ep = endpoints
        .iter()
        .find(|e| e.is_default)
        .cloned()
        .ok_or_else(|| anyhow!("未配置默认模型端点，worker 无法执行"))?;
    let model = ep
        .models
        .first()
        .cloned()
        .unwrap_or_else(|| "default".to_string());
    Ok((ep, model))
}

pub(crate) struct Completion {
    pub(crate) text: String,
    pub(crate) usage: Value,
    pub(crate) model: String,
    pub(crate) endpoint: String,
    /// 交付目录实际落盘清单（空 = 未产生文件或单次补全路径）。
    /// 核对器据此判断「文件是否真的写了」，而不是只听正文自述。
    pub(crate) files: Vec<Value>,
}
