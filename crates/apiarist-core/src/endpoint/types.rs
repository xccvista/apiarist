//! 端点常量与类型：会话覆盖、运行句柄、应用状态。

use std::collections::HashMap;
use std::sync::Arc;

use crate::context;
use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::permission::Broker;
use crate::state::Store;

pub(crate) const MAX_TOOL_ROUNDS: usize = 8;

/// 会话级模型参数覆盖（/temperature、/effort 命令与底部配置栏写入）。
/// v15 起随会话入库（sqlite 为唯一权威），不再存内存。
#[derive(Debug, Clone, Default)]
pub struct SessionOverride {
    pub temperature: Option<f64>,
    pub reasoning_effort: Option<String>,
}

impl SessionOverride {
    /// 从状态库读取会话覆盖；库不可达时按默认（无覆盖）处理，不阻断请求。
    pub(crate) fn load(store: &Store, session_id: &str) -> Self {
        let Ok(v) = store.session_override_get(session_id) else {
            return Self::default();
        };
        Self {
            temperature: v.get("temperature").and_then(|x| x.as_f64()),
            reasoning_effort: v
                .get("reasoningEffort")
                .and_then(|x| x.as_str())
                .map(str::to_string),
        }
    }

    /// 用新值覆盖指定字段并写库；`None` 表示清除该项（恢复默认）。
    pub(crate) fn save(&self, store: &Store, session_id: &str) -> std::result::Result<(), String> {
        store
            .session_override_set(
                session_id,
                self.temperature,
                self.reasoning_effort.as_deref(),
            )
            .map_err(|e| e.to_string())
    }
}

/// 一轮正在进行的 prompt：`session/cancel` 通过它通知流式循环收尾。
/// 轮结束后接收端被 drop，cancel.send 返回 Err，视为「无活跃轮」。
#[derive(Clone)]
pub struct RunHandle {
    pub cancel: tokio::sync::watch::Sender<bool>,
}

/// 该会话是否有活跃轮次：接收端仍存活说明 run_prompt 尚未收尾。
pub(crate) fn run_active(runs: &HashMap<String, RunHandle>, session_id: &str) -> bool {
    runs.get(session_id)
        .is_some_and(|h| h.cancel.receiver_count() > 0)
}

#[derive(Clone)]
pub struct AppConfig {
    pub max_context_messages: i64,
    pub max_tokens: u32,
    pub system_prompt: String,
    /// 自动压缩阈值（占模型上下文的百分比，1-100）。使用方夹紧后生效。
    pub compact_threshold_pct: u8,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            max_context_messages: 40,
            // 2026-12-09 用户裁定：32K 是本地模型单轮输出甜点（含思考链），
            // 用不完没有代价、更小会截断输出。教训见 AGENTS.md §3，不得调低。
            max_tokens: 32768,
            system_prompt: context::DEFAULT_SYSTEM_PROMPT.to_string(),
            compact_threshold_pct: 80,
        }
    }
}

pub struct App {
    pub store: Arc<Store>,
    pub models: Arc<ModelManager>,
    pub config: AppConfig,
    pub token: String,
    /// sessionId → 活跃轮取消句柄（轮结束后残留，send 失败即无活跃轮）
    pub runs: std::sync::Mutex<HashMap<String, RunHandle>>,
    /// 工具权限治理：待决请求 + 会话级授权记忆。
    pub broker: Arc<Broker>,
    /// 外部 MCP server 注册表（ADR 0010）。空配置时行为与接入前完全一致。
    pub mcp: Arc<McpRegistry>,
    /// **主会话与编排 worker 共用的执行依赖**：端点级缓存等。
    ///
    /// `store` / `models` / `broker` / `mcp` 在这里与 Runtime 里是同一批 `Arc` 的
    /// clone（构造点唯一在 `server::build_app`，不会分叉）。保留这几个字段是为了
    /// 不改动 298 处既有 `app.store` 引用——它们指向同一个对象。
    pub runtime: Arc<crate::agent::AgentRuntime>,
    /// 优雅停机信号（`kernel/shutdown` 写入）；所有 WS 连接订阅它以便主动收线。
    pub shutdown: tokio::sync::watch::Sender<bool>,
    /// 编排调度器（确定性循环 + 事件/outbox）。无编排时零开销。
    pub orch: Arc<crate::orchestrator::Orchestrator>,
}
