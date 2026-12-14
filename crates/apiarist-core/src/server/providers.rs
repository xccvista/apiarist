//! 启动期加载 `apiarist.toml`：把 `[[provider]]` 块写进状态库，并汇总两处「按端点」的
//! 启动配置（工具调用档位、上下文窗口）交给 `App`。
//!
//! 从 `server/mod.rs` 搬出来是行门禁（单文件 <300 行）下的职责拆分，行为不变：
//! 单个 provider 失败只告警、不阻断启动。

use crate::logging::LogErr;
use crate::mcp::McpServerConfig;
use crate::models::ModelManager;
use anyhow::Result;
use std::collections::HashMap;

/// 配置文件里显式声明、需要转交给 `App` 的两份按端点映射。
pub(crate) struct StartOverrides {
    /// 端点 → apiarist.toml 显式指定的工具调用档位（显式指定时跳过自动探测）。
    pub(crate) profile_overrides: HashMap<String, crate::tool_profile::ToolCallProfile>,
    /// 端点 → 模型上下文窗口（token）。缺省的端点不进这张表，由 `/props` 探测补齐。
    pub(crate) windows: HashMap<String, u32>,
    /// 端点 → 显式视觉能力（C16）。缺省的端点由 `/props` 探测补齐。
    pub(crate) visions: HashMap<String, bool>,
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
            compact_threshold_pct: None,
            mcp: Vec::new(),
        }
    }
}

/// 读取 apiarist.toml 并把 `[[provider]]` 块加载进模型管理：
/// 写入状态库 → 清单为空时从 `{base_url}/models` 拉取 → 设默认端点。
/// 单个 provider 失败只告警，不阻断启动。
pub(crate) async fn apply_config(models: &ModelManager) -> Result<StartOverrides> {
    use crate::config;
    use crate::provider;
    use crate::tool_profile::ToolCallProfile;

    let Some((path, cfg)) = config::load()? else {
        log::info!(
            "未找到 apiarist.toml（候选：{:?}）；模型服务可用 apiarist model add 配置",
            config::config_candidates()
        );
        return Ok(StartOverrides::empty());
    };
    log::info!("已读取配置文件: {}", path.display());
    // 内置浏览器预设：用户显式声明的同名 `[[mcp]]` 优先，不重复注入。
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
    // 档位是**按端点**的：只给某个端点显式指定档位，不应影响其它端点。
    let mut out = StartOverrides {
        mcp,
        ..StartOverrides::empty()
    };

    for p in &cfg.provider {
        if let Some(s) = p.tool_profile.as_deref() {
            if let Some(v) = ToolCallProfile::from_config(s) {
                log::info!(
                    "端点 {} 工具调用档位：{}（配置显式指定）",
                    p.name,
                    v.label()
                );
                out.profile_overrides.insert(p.name.clone(), v);
            } else if !s.trim().is_empty() && !s.trim().eq_ignore_ascii_case("auto") {
                log::warn!(
                    "端点 {} 的 tool_profile = {:?} 无法识别，回退为自动探测",
                    p.name,
                    s
                );
            }
        }
        // 上下文窗口同样是**按端点**的：窗口大小是模型/部署的属性，不是全局常量。
        if let Some(n) = p.context_window {
            if n >= crate::endpoint::context_guard::MIN_WINDOW {
                out.windows.insert(p.name.clone(), n);
                log::info!("端点 {} 上下文窗口：{} token（配置显式指定）", p.name, n);
            } else {
                log::warn!(
                    "端点 {} 的 context_window = {n} 过小（< {} token），忽略并改用自动探测",
                    p.name,
                    crate::endpoint::context_guard::MIN_WINDOW
                );
            }
        }
        let key = p.resolved_api_key();
        if let Some(v) = p.vision {
            out.visions.insert(p.name.clone(), v);
            log::info!("端点 {} 视觉能力：{}（配置显式指定）", p.name, v);
        }
        // 配置未显式给出清单时，保留库内已有缓存（避免拉取失败时把好清单冲掉）
        let initial_models: Vec<String> = if p.models.is_empty() {
            models.get(&p.name).map(|e| e.models).unwrap_or_default()
        } else {
            p.models.clone()
        };
        if let Err(e) = models.upsert(
            &p.name,
            &p.name,
            &p.base_url,
            key.as_deref(),
            &initial_models,
            p.default,
        ) {
            log::warn!("配置端点 {} 写入失败: {e}", p.name);
            continue;
        }

        // 模型清单：配置未显式给出 → 从模型服务的 /models 路由拉取
        if p.models.is_empty() {
            let fetch = tokio::time::timeout(
                std::time::Duration::from_secs(8),
                provider::list_models(&p.base_url, key.as_deref()),
            )
            .await;
            match fetch {
                Ok(Ok(list)) if !list.is_empty() => match models.set_models(&p.name, &list) {
                    Ok(_) => log::info!(
                        "端点 {}：模型清单已从 /models 拉取（{} 个）",
                        p.name,
                        list.len()
                    ),
                    Err(e) => log::warn!("端点 {} 清单写入失败: {e}", p.name),
                },
                Ok(Ok(_)) => log::warn!(
                    "端点 {} 的 /models 返回空清单，模型以首次对话时服务端裁决为准",
                    p.name
                ),
                Ok(Err(e)) => log::warn!("端点 {} 拉取模型清单失败: {e}", p.name),
                Err(_) => log::warn!(
                    "端点 {} 拉取模型清单超时（8s），清单留待会话预检重试",
                    p.name
                ),
            }
        }

        if p.default {
            models.set_default(&p.name).ignore_with_log("默认端点设置");
        }
        log::info!(
            "端点 {} 已加载: {}（默认={}）",
            p.name,
            p.base_url,
            p.default
        );
    }
    out.compact_threshold_pct = cfg.compact_threshold_pct;
    if let Some(v) = out.compact_threshold_pct {
        log::info!("自动压缩阈值：上下文占用达到模型窗口的 {v}%");
    }
    Ok(out)
}
