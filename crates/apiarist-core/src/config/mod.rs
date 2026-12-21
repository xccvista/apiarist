//! 配置文件（apiarist.toml）：内核启动时读取并加载 provider（模型服务）块。
//!
//! 查找顺序：`$APIARIST_CONFIG` → 从当前目录逐级向上 → 从可执行文件目录逐级向上
//! → 数据目录 `apiarist.toml`。向上递归是为了兼容「二进制放在 dist/、target/debug/
//! 等子目录里启动，而 apiarist.toml 在项目根」的常见布局（视图自动拉起内核时，
//! 内核继承视图的工作目录，往往不是项目根）。
//! 便携模式（exe 同目录有 `APIARIST_PORTABLE` 标记，ADR 0023 D5）例外：候选只限
//! 释放目录内——`$APIARIST_CONFIG` → 释放目录 `apiarist.toml` → `data/apiarist.toml`，
//! 不做向上搜索，杜绝捡到释放目录之外的无关配置。
//! 找不到任何配置文件**不是错误**——兼容纯 `apiarist model add` 的库内配置路径。
//!
//! 密钥支持两种写法：明文，或 `env:VAR_NAME` 引用环境变量（推荐）。

use anyhow::{Context, Result};
use serde::Deserialize;
use std::path::{Path, PathBuf};

#[derive(Deserialize, Debug, Clone)]
pub struct ProviderConfig {
    /// 端点 id，同时是状态库 `model_endpoints.id` 与 `providerRef` 的引用值。
    pub name: String,
    /// OpenAI 兼容根路径（如 `http://host:8080/v1`）。
    pub base_url: String,
    /// 明文密钥或 `env:VAR_NAME` 引用；缺省/空串视为无密钥。
    #[serde(default)]
    pub api_key: Option<String>,
    /// 模型清单；留空 → 启动时从 `{base_url}/models` 拉取。
    #[serde(default)]
    pub models: Vec<String>,
    /// 是否设为默认端点（新会话使用）。
    #[serde(default)]
    pub default: bool,
    /// 工具调用契约档位：`auto`（默认，启动时探测 `/props`）/
    /// `generic`（标准 OpenAI 兼容）/ `qwen3_strata`（Qwen3 + Strata 模板）。
    /// 显式给出时跳过自动探测。
    #[serde(default)]
    pub tool_profile: Option<String>,
    /// 该端点的模型上下文窗口（token），自动压缩按它算百分比。
    /// 缺省时从 `{root}/props` 的 `default_generation_settings.n_ctx` 探测，
    /// 探测不到退到 `endpoint::context_guard::FALLBACK_WINDOW`。
    #[serde(default)]
    pub context_window: Option<u32>,
    /// 该端点是否支持视觉输入（C16 工具结果带图）。缺省跟随 `/props` 的
    /// `modalities.vision` 探测；显式 `true/false` 覆盖探测结果。
    #[serde(default)]
    pub vision: Option<bool>,
    /// 并发互斥组名（缺省 = 端点 id）。同组端点共享 `exclusive_model` 规则，
    /// 例如轮转式网关把多个别名地址指向同一组。
    #[serde(default)]
    pub concurrency_group: Option<String>,
    /// 该组同一时刻是否只允许一个模型在途（缺省 false；轮转式网关应显式设 true）。
    #[serde(default)]
    pub exclusive_model: Option<bool>,
    /// 未在 `model` 里声明并发上限的模型使用的默认并发数（缺省 1，保守串行）。
    #[serde(default)]
    pub default_max_concurrency: Option<usize>,
    /// 按模型声明的观测覆盖、策展画像、并发上限与退役替代关系（`[[provider.model]]`）。
    #[serde(default)]
    pub model: Vec<ModelOverrideConfig>,
}

/// `[[provider.model]]`：单个模型的覆盖项与策展画像。
///
/// 画像字段会原样出现在对外 `apiarist_models` 的 `models[]` 里，供外部 Agent
/// 按能力选型；`retired = true` 的条目只用于退役判定与替代指针，不进模型清单。
#[derive(Deserialize, Debug, Clone, Default)]
pub struct ModelOverrideConfig {
    /// 模型名（与服务端 `/models` 的 id 一致）。
    pub name: String,
    /// 该模型同时可并发的请求数上限（缺省取端点 `default_max_concurrency`，再缺省 1）。
    #[serde(default)]
    pub max_concurrency: Option<usize>,
    /// 上下文窗口覆盖（优先于 `/models` 的 `max_model_len` 与 `/props` 探测）。
    #[serde(default)]
    pub context_window: Option<u32>,
    /// 视觉能力覆盖（实测不可用但服务端声明可用时显式设 false）。
    #[serde(default)]
    pub vision: Option<bool>,
    /// 适用任务标签（受控词表，如 review / narrow-edit / mechanical-extract）。
    #[serde(default)]
    pub tags: Vec<String>,
    /// 适用场景（人类可读，供外部 Agent 选型参考）。
    #[serde(default)]
    pub use_cases: Vec<String>,
    #[serde(default)]
    pub strengths: Vec<String>,
    #[serde(default)]
    pub limits: Vec<String>,
    /// 建议绑定的编排角色（research / implement / review / refactor）。
    #[serde(default)]
    pub recommended_roles: Vec<String>,
    /// 声明该模型已下线：对账时强制退役，且不从 `/models` 恢复为 active。
    #[serde(default)]
    pub retired: bool,
    /// 退役后的替代模型（可多个：一次切换可以是一对多替代）。
    #[serde(default)]
    pub replaced_by: Vec<String>,
}

/// 内置浏览器桥接（opt-in）。两个开关相互独立，可同时开启：
/// - `extension`：注入 Playwright MCP 预设，经浏览器扩展接管用户**已登录**的
///   标签页（复用 cookie / 登录态）；扩展需先在 Chrome / Edge 安装。
/// - `engine`：注入轻量隔离引擎预设（当前支持 `obscura`，原生 MCP stdio），
///   V8 渲染真 JS、无登录态；需已安装 obscura 并在 PATH。
///
/// 未安装对应程序时只让该 server 不可用，不阻断启动（与 `[[mcp]]` 降级一致）。
#[derive(Deserialize, Debug, Clone, Default)]
pub struct BrowserConfig {
    /// `true` = 内置拉起 `npx -y @playwright/mcp@latest --extension`。
    #[serde(default)]
    pub extension: bool,
    /// 轻量浏览器引擎（当前支持 `obscura`，大小写不敏感）。缺省空 = 不注入。
    #[serde(default)]
    pub engine: String,
}

#[derive(Deserialize, Debug, Clone, Default)]
pub struct ApiaristConfig {
    #[serde(default)]
    pub provider: Vec<ProviderConfig>,
    /// 浏览器接入开关（默认全关，行为与未开启时完全一致）：
    /// `extension` 扩展桥接 / `engine` 轻量隔离引擎，详见 [`BrowserConfig`]。
    #[serde(default)]
    pub browser: BrowserConfig,
    /// 自动压缩阈值：占用达到模型上下文的该百分比时在轮前压缩历史（1-100，
    /// 越界值由使用方夹紧）。缺省 80，见 `endpoint::context_guard`。
    #[serde(default)]
    pub compact_threshold_pct: Option<u8>,
    /// 外部 MCP server（ADR 0010）。缺省为空 = 不接入，行为与接入前完全一致。
    #[serde(default)]
    pub mcp: Vec<crate::mcp::config::McpServerConfig>,
    /// 默认路由模型名。显式声明后默认路由不再依赖模型数组顺序；缺省时退回
    /// 「默认端点首个可用模型」。声明了但不可用会在对账时告警且解析直接失败。
    #[serde(default)]
    pub default_model: Option<String>,
}

/// 配置文件的候选路径，按优先级排列。
pub fn config_candidates() -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(p) = std::env::var("APIARIST_CONFIG") {
        v.push(PathBuf::from(p));
    }
    // 便携模式（ADR 0023 D5）：候选只限释放目录内，不做向上搜索。
    if let Some(root) = crate::paths::portable_root() {
        v.extend(portable_config_candidates(&root));
        return v;
    }
    if let Ok(cwd) = std::env::current_dir() {
        collect_upward(&mut v, &cwd);
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            collect_upward(&mut v, dir);
        }
    }
    v.push(crate::paths::data_dir().join("apiarist.toml"));
    v
}

/// 便携模式的候选路径（纯函数，便于单测）：释放目录直下 `apiarist.toml` 优先，
/// 其后是 `data/` 子目录；两者都在释放目录内（ADR 0023 D5）。
pub(crate) fn portable_config_candidates(root: &Path) -> Vec<PathBuf> {
    vec![
        root.join("apiarist.toml"),
        crate::paths::portable_data_root(root).join("apiarist.toml"),
    ]
}

/// 把 `start` 及其每一级祖先目录下的 `apiarist.toml` 加入候选（去重，保持顺序）。
fn collect_upward(out: &mut Vec<PathBuf>, start: &Path) {
    for dir in start.ancestors() {
        let cand = dir.join("apiarist.toml");
        if !out.contains(&cand) {
            out.push(cand);
        }
    }
}

/// 读取第一个存在的配置文件；None = 没有任何配置文件。
///
/// # Errors
///
/// - 找到候选文件但读取失败（权限 / IO）；
/// - 文件内容不是合法 TOML 或字段类型与 `ApiaristConfig` 不符；
/// - 字段级校验不通过（缺口 #9）：`provider[].name` / `base_url` 为空、
///   `tool_profile` 不在词表、`context_window` 过小、`compact_threshold_pct` 越界、
///   `[browser] engine` 取值不支持。
///   配置文件是用户手写入口，校验失败必须显式报错，不得静默回退。
///   (无任何候选文件存在时返回 `Ok(None)`，不算错误。)
pub fn load() -> Result<Option<(PathBuf, ApiaristConfig)>> {
    for p in config_candidates() {
        if p.is_file() {
            let raw = std::fs::read_to_string(&p)
                .with_context(|| format!("读取配置文件失败: {}", p.display()))?;
            let cfg: ApiaristConfig = toml::from_str(&raw)
                .with_context(|| format!("配置文件解析失败（TOML）: {}", p.display()))?;
            cfg.validate()
                .with_context(|| format!("配置文件校验失败: {}", p.display()))?;
            return Ok(Some((p, cfg)));
        }
    }
    Ok(None)
}

impl ApiaristConfig {
    /// 字段级校验：在解析之后、使用之前把住入口（缺口 #9）。
    ///
    /// 只拒绝**必然出错**的取值；`tool_profile` 无法识别时维持旧行为
    /// （启动时回退自动探测 + 告警），不在此处收紧。
    pub fn validate(&self) -> Result<()> {
        for p in &self.provider {
            anyhow::ensure!(!p.name.trim().is_empty(), "provider[].name 不能为空");
            anyhow::ensure!(
                !p.base_url.trim().is_empty(),
                "provider[{}] base_url 不能为空",
                p.name
            );
            if let Some(n) = p.context_window {
                anyhow::ensure!(
                    n >= crate::endpoint::context_guard::MIN_WINDOW,
                    "provider[{}] context_window = {n} 过小（< {} token）",
                    p.name,
                    crate::endpoint::context_guard::MIN_WINDOW
                );
            }
            anyhow::ensure!(
                p.default_max_concurrency.is_none_or(|n| n >= 1),
                "provider[{}] default_max_concurrency 必须 ≥ 1",
                p.name
            );
            let mut seen_models: Vec<&str> = Vec::new();
            for m in &p.model {
                let name = m.name.trim();
                anyhow::ensure!(
                    !name.is_empty(),
                    "provider[{}] model[].name 不能为空",
                    p.name
                );
                anyhow::ensure!(
                    !seen_models.contains(&name),
                    "provider[{}] model[] 模型名重复: {name}",
                    p.name
                );
                seen_models.push(name);
                anyhow::ensure!(
                    m.max_concurrency.is_none_or(|n| n >= 1),
                    "provider[{}] 模型 {name} 的 max_concurrency 必须 ≥ 1",
                    p.name
                );
                if let Some(n) = m.context_window {
                    anyhow::ensure!(
                        n >= crate::endpoint::context_guard::MIN_WINDOW,
                        "provider[{}] 模型 {name} 的 context_window = {n} 过小（< {} token）",
                        p.name,
                        crate::endpoint::context_guard::MIN_WINDOW
                    );
                }
            }
        }
        if let Some(m) = &self.default_model {
            anyhow::ensure!(
                !m.trim().is_empty(),
                "default_model 不能为空白字符串（不设置请省略该字段）"
            );
        }
        if let Some(pct) = self.compact_threshold_pct {
            anyhow::ensure!(
                (1..=100).contains(&pct),
                "compact_threshold_pct = {pct} 越界（取值 1–100）"
            );
        }
        let engine = self.browser.engine.trim();
        anyhow::ensure!(
            engine.is_empty() || crate::mcp::config::engine_supported(engine),
            "[browser] engine = \"{engine}\" 不支持（当前支持：obscura）"
        );
        Ok(())
    }
}

impl ProviderConfig {
    /// 解析 `env:` 引用后的实际密钥；None = 该端点不发送密钥。
    pub fn resolved_api_key(&self) -> Option<String> {
        let raw = self.api_key.as_deref()?.trim();
        if raw.is_empty() {
            return None;
        }
        if let Some(var) = raw.strip_prefix("env:") {
            return std::env::var(var).ok().filter(|s| !s.is_empty());
        }
        Some(raw.to_string())
    }
}

#[cfg(test)]
mod tests;
