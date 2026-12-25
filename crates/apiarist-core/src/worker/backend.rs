//! worker：后端抽象与 LLM 实现骨架。

use crate::agent::AgentRuntime;
use crate::state::{EndpointRow, ScopeRow, TaskRow};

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
    /// 该任务当前是否具备核对条件：默认与 `available()` 一致；LLM 后端按
    /// 核对专用解析链（含 review 回退、protected 锁指纹）判定（ADR 0041 D2/D7）。
    fn can_verify(&self, task: &TaskRow) -> bool {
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
/// 需要的状态库 / 模型管理器 / 审批 broker / MCP / 端点缓存只有一份真相。
pub struct LlmWorker {
    pub(crate) rt: Arc<AgentRuntime>,
}

impl LlmWorker {
    pub fn new(rt: Arc<AgentRuntime>) -> Self {
        Self { rt }
    }

    /// 按链解析执行端点与模型名（模型目录 ADR 0040）：任务指定模型 → 角色绑定模型 →
    /// 父会话模型 → 默认路由。
    ///
    /// 前三级只要写了模型名，就必须命中当前可用清单；找不到（含已下线）直接报错并
    /// 带出替代信息，**不再静默回落到下一级**。只有没写模型名时才走默认路由。
    pub(crate) fn resolve_for(&self, task: &TaskRow) -> Result<(EndpointRow, String)> {
        let endpoints = self.rt.models.list()?;
        if let Some(name) = non_empty(task.model.as_deref()) {
            return self
                .rt
                .models
                .resolve_explicit(&endpoints, name)
                .map_err(|e| anyhow!("任务指定模型不可用：{e}"));
        }
        if let Some(role) = non_empty(task.role.as_deref()) {
            if let Some(entry) = crate::settings_roles::find(&self.rt.store, role) {
                if let Some(bound) = non_empty(entry.get("model").and_then(Value::as_str)) {
                    return self
                        .rt
                        .models
                        .resolve_explicit(&endpoints, bound)
                        .map_err(|e| anyhow!("角色 {role} 绑定的模型不可用：{e}"));
                }
            }
        }
        // 父会话模型：orch_create 不再预拷会话模型进 task.model，未显式指定模型
        // 且未命中角色绑定的工具任务落到这一级；无父会话的 RPC 创建面直接走默认路由。
        if let Some(id) = task.parent_session_id.as_deref() {
            let session = self.rt.store.get_session(id).unwrap_or_else(|e| {
                eprintln!("父会话 {id} 读取失败，跳过会话模型档: {e}");
                None
            });
            if let Some(name) = non_empty(session.as_ref().and_then(|s| s.model.as_deref())) {
                return self
                    .rt
                    .models
                    .resolve_explicit(&endpoints, name)
                    .map_err(|e| anyhow!("父会话模型不可用：{e}"));
            }
        }
        self.rt.models.resolve_default(&endpoints)
    }

    /// 核对专用模型解析（ADR 0041 D7）：
    /// - protected scope 恒走 `resolve_for(task)`，保证与知识授权接收端指纹一致；
    /// - 非 protected 优先 `review` 角色绑定的模型；绑定模型已下线/不存在时回退
    ///   `resolve_for(task)` 并记录 `review_fallback_reason`，不阻断核对；未绑定 review 走 `resolve_for`。
    pub(crate) fn resolve_for_verify(&self, task: &TaskRow) -> Result<VerifyRoute> {
        if crate::knowledge::delivery::scope::protected(&self.rt.store, &task.scope_id)? {
            let (endpoint, model) = self.resolve_for(task)?;
            return Ok(VerifyRoute {
                endpoint,
                model,
                independent: false,
                review_fallback_reason: None,
            });
        }
        let endpoints = self.rt.models.list()?;
        let review_bound =
            crate::settings_roles::find(&self.rt.store, "review").and_then(|entry| {
                non_empty(entry.get("model").and_then(Value::as_str)).map(str::to_string)
            });
        if let Some(bound) = review_bound {
            match self.rt.models.resolve_explicit(&endpoints, &bound) {
                Ok((endpoint, model)) => {
                    let author = non_empty(
                        task.claim
                            .as_ref()
                            .and_then(|c| c.get("model"))
                            .and_then(Value::as_str),
                    )
                    .or_else(|| non_empty(task.model.as_deref()));
                    let independent = author.map(|a| a != model.as_str()).unwrap_or(true);
                    return Ok(VerifyRoute {
                        endpoint,
                        model,
                        independent,
                        review_fallback_reason: None,
                    });
                }
                Err(err) => {
                    let (endpoint, model) = self.resolve_for(task)?;
                    return Ok(VerifyRoute {
                        endpoint,
                        model,
                        independent: false,
                        review_fallback_reason: Some(format!(
                            "review 绑定模型 {bound} 不可用，已回退任务解析链：{err}"
                        )),
                    });
                }
            }
        }
        let (endpoint, model) = self.resolve_for(task)?;
        Ok(VerifyRoute {
            endpoint,
            model,
            independent: false,
            review_fallback_reason: None,
        })
    }

    /// 无任务场景（窗口核对）的默认路由解析。
    pub(crate) fn resolve_default(&self) -> Result<(EndpointRow, String)> {
        self.rt.models.resolve_default(&self.rt.models.list()?)
    }

    /// 角色 prompt（D5）：task.role 绑定条目的 prompt 字段；
    /// 未绑定 / 缺字段 / 空串返回 None。
    pub(crate) fn role_prompt_for(&self, task: &TaskRow) -> Option<String> {
        let role = non_empty(task.role.as_deref())?;
        let entry = crate::settings_roles::find(&self.rt.store, role)?;
        entry
            .get("prompt")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .map(str::to_string)
    }
}

fn non_empty(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|s| !s.is_empty())
}

/// 核对路由解析结果（含独立性与回退留痕字段）。
pub(crate) struct VerifyRoute {
    pub(crate) endpoint: EndpointRow,
    pub(crate) model: String,
    pub(crate) independent: bool,
    pub(crate) review_fallback_reason: Option<String>,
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
