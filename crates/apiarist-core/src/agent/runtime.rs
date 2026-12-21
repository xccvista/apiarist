//! agent 执行运行时：主会话与编排 worker 共用的依赖集合。
//!
//! # 为什么需要它
//!
//! 「跑一轮 agent」需要同一批依赖：状态库、模型管理器、审批 broker、MCP 注册表，
//! 外加一组**端点级缓存**。此前这批东西挂在 `App` 上，而编排 worker 手里只有
//! `LlmWorker`——于是 worker 侧只能每次现调 `tool_profile::detect` 重新探测端点能力，
//! 主会话则走缓存。同一个端点被两条路径用两种成本对待，这就是不对称。
//!
//! 把依赖收进一个 [`AgentRuntime`]，`App` 与 `LlmWorker` 各持一个 `Arc`，
//! 执行循环只认它。裁定出处：2026-12-08「worker 与主 agent 本质一样，都是一等公民」。
//!
//! # 为什么不含 config
//!
//! [`AppConfig`] 是主会话的进程级配置（上下文条数、压缩阈值），而 worker 的采样与
//! 预算走 [`crate::agent`] 的轮次请求显式字段。让 Runtime 持有 config 只会造成
//! 「两份配置谁是真相」的问题，收益为零。

use std::collections::HashMap;
use std::sync::Arc;

use crate::mcp::McpRegistry;
use crate::models::ModelManager;
use crate::permission::Broker;
use crate::state::Store;
use crate::tool_profile::{self, ToolCallProfile};

use super::window::ToolWindow;

mod cache;

pub(crate) use cache::EndpointCache;

/// 主会话与编排 worker 共用的执行依赖。
pub struct AgentRuntime {
    pub store: Arc<Store>,
    pub models: Arc<ModelManager>,
    pub broker: Arc<Broker>,
    pub mcp: Arc<McpRegistry>,
    /// 端点级缓存：显式配置 + 探测结果。
    pub endpoints: Arc<EndpointCache>,
    /// 按会话的工具窗口冻结（B2）：窗口内工具集字节级不变，压缩后重新规划。
    pub window: Arc<ToolWindow>,
}

impl AgentRuntime {
    /// 构造运行时。`overrides` 是 apiarist.toml 里按端点名声明的显式档位/窗口/视觉。
    pub fn new(
        store: Arc<Store>,
        models: Arc<ModelManager>,
        broker: Arc<Broker>,
        mcp: Arc<McpRegistry>,
        overrides: ProviderOverrides,
    ) -> Arc<Self> {
        Arc::new(Self {
            store,
            models,
            broker,
            mcp,
            endpoints: Arc::new(EndpointCache::new(overrides)),
            window: Arc::new(ToolWindow::new()),
        })
    }

    /// 配置热重载后整体替换显式覆盖并清空探测缓存（ADR 0040 D3）。
    pub fn replace_overrides(&self, overrides: ProviderOverrides) {
        self.endpoints.replace_overrides(overrides);
    }

    /// 解析该端点上该模型的工具契约与视觉能力：显式配置 → 缓存 → `/props` 探测。
    ///
    /// `model` 参与探测与缓存键：多模型网关（radiance 这类）不同模型的档位可能不同，
    /// 且不带 model 探测会直接 400。此前主会话传 `None`、worker 传 `Some(model)`，
    /// 共用一张按端点键控的表就是互相投毒——现在统一带 model。
    ///
    /// 放在 Runtime 上而不是 `endpoint` 里：worker 与主会话共用同一份探测结果，
    /// 而 worker 手里没有 `App`，也没有理由为了读一张缓存去依赖端点模块。
    pub async fn caps(
        &self,
        endpoint_id: &str,
        model: &str,
        base_url: &str,
        api_key: Option<&str>,
    ) -> tool_profile::EndpointCaps {
        let cache = &self.endpoints;
        if let (Some(profile), Some(vision)) = (
            cache.cached_profile(endpoint_id, model),
            cache.cached_vision(endpoint_id, model),
        ) {
            return tool_profile::EndpointCaps { profile, vision };
        }
        // 显式配置 / 缓存命中已在上面返回；走到这里才探测。
        let detected = tool_profile::detect(base_url, api_key, Some(model)).await;
        let caps = tool_profile::EndpointCaps {
            profile: cache
                .cached_profile(endpoint_id, model)
                .unwrap_or(detected.profile),
            vision: cache
                .cached_vision(endpoint_id, model)
                .unwrap_or(detected.vision),
        };
        cache.remember_caps(endpoint_id, model, caps.profile, caps.vision);
        log::info!(
            "端点 {} 模型 {} 工具调用档位：{}{}；视觉输入：{}",
            endpoint_id,
            model,
            caps.profile.label(),
            if caps.profile == ToolCallProfile::Generic {
                "（标准 OpenAI 兼容）"
            } else {
                "（自动探测）"
            },
            if caps.vision {
                "支持"
            } else {
                "不支持（图片降级为占位）"
            }
        );
        caps
    }

    /// 只取工具调用档位（多处调用方不需要视觉能力）。
    pub async fn profile(
        &self,
        endpoint_id: &str,
        model: &str,
        base_url: &str,
        api_key: Option<&str>,
    ) -> ToolCallProfile {
        self.caps(endpoint_id, model, base_url, api_key)
            .await
            .profile
    }
}

/// apiarist.toml 的显式覆盖：端点级旧字段 + `[[provider.model]]` 模型级覆盖。
pub type ModelKey = (String, String);

#[derive(Default)]
pub struct ProviderOverrides {
    /// 端点名 → 工具调用档位。
    pub profiles: HashMap<String, ToolCallProfile>,
    /// 端点名 → 上下文窗口（端点级旧字段）。
    pub windows: HashMap<String, u32>,
    /// 端点名 → 视觉能力（端点级旧字段）。
    pub visions: HashMap<String, bool>,
    /// `(端点名, 模型名)` → 上下文窗口覆盖（优先于端点级）。
    pub model_windows: HashMap<ModelKey, u32>,
    /// `(端点名, 模型名)` → 视觉能力覆盖（优先于端点级）。
    pub model_visions: HashMap<ModelKey, bool>,
}
