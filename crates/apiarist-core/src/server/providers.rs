//! 启动期加载 `apiarist.toml`：装配 MCP 启动配置，并把 `[[provider]]` 块交给
//! `config_apply::apply_loaded`（与热重载共用同一份对账/并发规则实现）。
//!
//! 从 `server/mod.rs` 搬出来是行门禁（单文件 <300 行）下的职责拆分。
//! 单个 provider 发现失败只告警、不阻断启动；目录保留已有 active 清单。

use crate::mcp::McpServerConfig;
use crate::models::ModelManager;
use anyhow::Result;
use std::collections::HashMap;

use super::config_apply;

/// 配置文件里显式声明、需要转交给 `App` 的启动覆盖项。
pub(crate) struct StartOverrides {
    /// 端点 → apiarist.toml 显式指定的工具调用档位（显式指定时跳过自动探测）。
    pub(crate) profile_overrides: HashMap<String, crate::tool_profile::ToolCallProfile>,
    /// 端点 → 模型上下文窗口（token）。端点级旧字段，优先级低于模型级。
    pub(crate) windows: HashMap<String, u32>,
    /// 端点 → 显式视觉能力（C16）。端点级旧字段，优先级低于模型级。
    pub(crate) visions: HashMap<String, bool>,
    /// (端点, 模型) → 上下文窗口覆盖。
    pub(crate) model_windows: HashMap<(String, String), u32>,
    /// (端点, 模型) → 视觉能力覆盖。
    pub(crate) model_visions: HashMap<(String, String), bool>,
    /// 自动压缩阈值（百分比）；缺省沿用 `AppConfig::default` 的 80。
    pub(crate) compact_threshold_pct: Option<u8>,
    pub(crate) mcp: Vec<McpServerConfig>,
}

impl StartOverrides {
    pub(crate) fn empty() -> Self {
        Self {
            profile_overrides: HashMap::new(),
            windows: HashMap::new(),
            visions: HashMap::new(),
            model_windows: HashMap::new(),
            model_visions: HashMap::new(),
            compact_threshold_pct: None,
            mcp: Vec::new(),
        }
    }

    /// 转成运行时端点缓存使用的显式覆盖（丢弃启动期 MCP/压缩阈值字段）。
    pub(crate) fn into_provider_overrides(self) -> crate::agent::ProviderOverrides {
        crate::agent::ProviderOverrides {
            profiles: self.profile_overrides,
            windows: self.windows,
            visions: self.visions,
            model_windows: self.model_windows,
            model_visions: self.model_visions,
        }
    }
}

/// 读取 apiarist.toml 并把 `[[provider]]` 块加载进模型管理：
/// 写入状态库 → 无论配置是否写了 `models` 都从 `{base_url}/models` 拉取对账 →
/// 安装并发规则与端点规则 → 设默认端点 / 默认模型。
pub(crate) async fn apply_config(models: &ModelManager) -> Result<StartOverrides> {
    use crate::config;

    let Some((path, cfg)) = config::load()? else {
        log::info!(
            "未找到 apiarist.toml（候选：{:?}）；模型服务可用 apiarist model add 配置",
            config::config_candidates()
        );
        return Ok(StartOverrides::empty());
    };
    log::info!("已读取配置文件: {}", path.display());
    let mcp = crate::mcp::config::merge_builtin(
        cfg.mcp.clone(),
        cfg.browser.extension,
        &cfg.browser.engine,
    );
    if cfg.browser.extension {
        log::info!(
            "浏览器扩展桥接已启用（{}）；需先在 Chrome / Edge 安装 Playwright 扩展",
            crate::mcp::config::BROWSER_PRESET_NAME
        );
    }
    if crate::mcp::config::engine_supported(&cfg.browser.engine) {
        log::info!(
            "轻量浏览器引擎已启用（{}）；需已安装 obscura 并在 PATH（原生 MCP：obscura mcp）",
            crate::mcp::config::OBSCURA_PRESET_NAME
        );
    }
    if !mcp.is_empty() {
        log::info!("MCP server 配置：{} 个（见 ADR 0010）", mcp.len());
    }
    let mut out = config_apply::apply_loaded(models, &cfg).await?.overrides;
    out.mcp = mcp;
    Ok(out)
}
