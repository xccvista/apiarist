//! `[[mcp]]` 配置块（`apiarist.toml`），与 `[[provider]]` 并列、走同一套查找顺序。

use anyhow::{ensure, Result};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::PathBuf;

/// 一个 MCP server 的声明。`name` 是 **apiarist 侧 id**，用于工具前缀与授权粒度，
/// 不取 server 自报的 `serverInfo.name`（规范：不保证唯一、不可用于安全决策）。
#[derive(Deserialize, Debug, Clone)]
pub struct McpServerConfig {
    /// apiarist 侧 id，同时也是工具名前缀与授权记忆键。
    pub name: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// V1 只支持 `"stdio"`；`http` 明确报错，不静默忽略（ADR 0010 M3）。
    #[serde(default = "default_transport")]
    pub transport: String,
    /// stdio 子进程命令。
    #[serde(default)]
    pub command: Option<String>,
    #[serde(default)]
    pub args: Vec<String>,
    /// 附加环境变量；值支持 `env:VAR_NAME` 引用，与 provider 密钥同一套规则。
    #[serde(default)]
    pub env: HashMap<String, String>,
    /// 子进程工作目录；缺省继承内核当前目录。
    #[serde(default)]
    pub cwd: Option<PathBuf>,
    /// 工具白名单（原始工具名）。空 = 全部放行；建议显式列名。
    #[serde(default)]
    pub available_tools: Vec<String>,
    /// 单次 `tools/call` 超时（秒），钳制到 1..=600。
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
    /// `auto`（默认，dual-era 探测）/ `2026-07-28`（仅 discover）/ `2025-11-25`（仅 initialize）。
    #[serde(default = "default_protocol")]
    pub protocol_version: String,
}

fn default_true() -> bool {
    true
}
fn default_transport() -> String {
    "stdio".into()
}
fn default_timeout() -> u64 {
    120
}
fn default_protocol() -> String {
    "auto".into()
}

/// 内置浏览器桥接预设的 apiarist 侧 id（工具前缀 `playwright__`、授权粒度都用它）。
pub const BROWSER_PRESET_NAME: &str = "playwright";

/// 「用户已登录浏览器」扩展桥接预设：Playwright MCP 经浏览器扩展接管现有标签页，
/// 复用 cookie / 登录态 / 已装扩展。扩展需用户先在 Chrome / Edge 安装（见 README）；
/// 未安装时 server 只标不可用，不阻断内核启动。
///
/// 工具名对外为 `playwright__browser_*`，调用一律经授权面板确认（ADR 0010）。
/// 不设 `available_tools` 白名单：该 server 的工具全部限定在浏览器内，
/// 且逐调用授权已经覆盖写语义；需要更严的白名单时改用显式 `[[mcp]]`。
pub fn browser_extension_preset() -> McpServerConfig {
    McpServerConfig {
        name: BROWSER_PRESET_NAME.into(),
        enabled: true,
        transport: default_transport(),
        command: Some("npx".into()),
        args: vec![
            "-y".into(),
            "@playwright/mcp@latest".into(),
            "--extension".into(),
        ],
        env: HashMap::new(),
        cwd: None,
        available_tools: Vec::new(),
        timeout_secs: default_timeout(),
        protocol_version: default_protocol(),
    }
}

/// 轻量浏览器引擎预设的 apiarist 侧 id（工具前缀 `obscura__`、授权粒度都用它）。
pub const OBSCURA_PRESET_NAME: &str = "obscura";

/// 「轻量隔离引擎」预设：obscura 原生 MCP（`obscura mcp`，stdio），V8 渲染真 JS、
/// 毫秒级启动、**无登录态**（需登录态的场景走扩展桥接或显式 `[[mcp]]`）。
/// 需用户已安装 obscura 并在 PATH；未安装时 server 只标不可用，不阻断内核启动。
/// 工具名对外为 `obscura__*`，调用一律经授权面板确认（ADR 0010）。
/// 与扩展桥接同样不设 `available_tools` 白名单：逐调用授权已覆盖写语义。
pub fn obscura_preset() -> McpServerConfig {
    McpServerConfig {
        name: OBSCURA_PRESET_NAME.into(),
        enabled: true,
        transport: default_transport(),
        command: Some("obscura".into()),
        args: vec!["mcp".into()],
        env: HashMap::new(),
        cwd: None,
        available_tools: Vec::new(),
        timeout_secs: default_timeout(),
        protocol_version: default_protocol(),
    }
}

/// `[browser] engine` 取值是否受支持：trim + 大小写不敏感，
/// 对齐 `APIARIST_WEB_SEARCH_PROVIDER` 显式指定的口径。
pub fn engine_supported(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case(OBSCURA_PRESET_NAME)
}

/// 把内置预设并入用户声明的 server 列表：未开启时不注入；同名 `[[mcp]]`
/// 由用户显式配置优先（不覆盖、不重复），返回值保持用户声明在前。
/// `extension` 与 `engine` 是相互独立的 opt-in，可同时开启
/// （两个预设的工具前缀与适用场景不同：登录态接管 vs 轻量隔离渲染）。
pub fn merge_builtin(
    mut servers: Vec<McpServerConfig>,
    browser_extension: bool,
    browser_engine: &str,
) -> Vec<McpServerConfig> {
    if browser_extension && !servers.iter().any(|s| s.name == BROWSER_PRESET_NAME) {
        servers.push(browser_extension_preset());
    }
    if engine_supported(browser_engine) && !servers.iter().any(|s| s.name == OBSCURA_PRESET_NAME) {
        servers.push(obscura_preset());
    }
    servers
}

impl McpServerConfig {
    /// 启动前校验：配置错误只让该 server 不可用，不阻断内核启动。
    pub fn validate(&self) -> Result<()> {
        ensure!(!self.name.trim().is_empty(), "[[mcp]] name 不能为空");
        ensure!(
            self.name.len() <= 64
                && self
                    .name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')),
            "[[mcp]] name 只允许 [A-Za-z0-9_.-] 且不超过 64 字符：{}",
            self.name
        );
        ensure!(
            self.transport.eq_ignore_ascii_case("stdio"),
            "[[mcp]] {} 的 transport={:?}：V1 只支持 stdio（ADR 0010 M3）",
            self.name,
            self.transport
        );
        ensure!(
            self.command
                .as_deref()
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false),
            "[[mcp]] {} 缺少 command",
            self.name
        );
        Ok(())
    }

    pub fn timeout(&self) -> u64 {
        self.timeout_secs.clamp(1, 600)
    }

    /// 解析 `env:` 引用后的实际环境变量表；未设置的引用直接跳过而不是塞空值。
    pub fn resolved_env(&self) -> HashMap<String, String> {
        let mut out = HashMap::new();
        for (k, raw) in &self.env {
            let value = match raw.strip_prefix("env:") {
                Some(var) => match std::env::var(var) {
                    Ok(v) if !v.is_empty() => v,
                    _ => continue,
                },
                None => raw.clone(),
            };
            out.insert(k.clone(), value);
        }
        out
    }

    pub fn is_tool_allowed(&self, tool: &str) -> bool {
        self.available_tools.is_empty() || self.available_tools.iter().any(|n| n == tool)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        browser_extension_preset, engine_supported, merge_builtin, obscura_preset, McpServerConfig,
        BROWSER_PRESET_NAME, OBSCURA_PRESET_NAME,
    };
    use serde::Deserialize;

    /// 用 TOML 构造用户声明的 server，避免测试里逐个字段手写。
    fn parse(raw: &str) -> Vec<McpServerConfig> {
        #[derive(Deserialize)]
        struct Cfg {
            #[serde(default)]
            mcp: Vec<McpServerConfig>,
        }
        toml::from_str::<Cfg>(raw)
            .expect("测试用 TOML 应可解析")
            .mcp
    }

    #[test]
    fn browser_preset_is_a_valid_extension_bridge() {
        let preset = browser_extension_preset();
        assert_eq!(preset.name, BROWSER_PRESET_NAME);
        assert!(preset.enabled);
        assert_eq!(preset.transport, "stdio");
        assert_eq!(preset.command.as_deref(), Some("npx"));
        assert_eq!(preset.args, ["-y", "@playwright/mcp@latest", "--extension"]);
        preset.validate().expect("内置预设应通过启动校验");
    }

    #[test]
    fn merge_builtin_respects_opt_in() {
        assert!(merge_builtin(Vec::new(), false, "").is_empty());
        let injected = merge_builtin(Vec::new(), true, "");
        assert_eq!(injected.len(), 1);
        assert_eq!(injected[0].name, BROWSER_PRESET_NAME);
    }

    #[test]
    fn merge_builtin_never_overrides_user_declared_server() {
        let user = parse(
            "[[mcp]]\nname = \"playwright\"\ncommand = \"my-playwright-mcp\"\n\
             args = [\"--extension\", \"--profile-dir-name=Profile 1\"]\n",
        );
        let merged = merge_builtin(user, true, "");
        assert_eq!(merged.len(), 1, "同名时不应重复注入");
        assert_eq!(merged[0].command.as_deref(), Some("my-playwright-mcp"));
        assert_eq!(merged[0].args.len(), 2);
    }

    #[test]
    fn obscura_preset_is_a_valid_stdio_server() {
        let preset = obscura_preset();
        assert_eq!(preset.name, OBSCURA_PRESET_NAME);
        assert!(preset.enabled);
        assert_eq!(preset.transport, "stdio");
        assert_eq!(preset.command.as_deref(), Some("obscura"));
        assert_eq!(preset.args, ["mcp"]);
        preset.validate().expect("内置预设应通过启动校验");
    }

    #[test]
    fn engine_supported_matches_trimmed_case_insensitive_obscura() {
        assert!(engine_supported("obscura"));
        assert!(engine_supported(" Obscura "));
        assert!(engine_supported("OBSCURA"));
        assert!(!engine_supported(""));
        assert!(!engine_supported("chrome"));
    }

    #[test]
    fn obscura_engine_injects_preset_only_when_enabled() {
        let injected = merge_builtin(Vec::new(), false, "obscura");
        assert_eq!(injected.len(), 1);
        assert_eq!(injected[0].name, OBSCURA_PRESET_NAME);
        // 未知取值不注入也不报错：入口校验（config::validate）已把住非法值。
        assert!(merge_builtin(Vec::new(), false, "chrome").is_empty());
    }

    #[test]
    fn obscura_engine_never_overrides_user_declared_server() {
        let user = parse("[[mcp]]\nname = \"obscura\"\ncommand = \"/opt/obscura\"\n");
        let merged = merge_builtin(user, false, "obscura");
        assert_eq!(merged.len(), 1, "同名时不应重复注入");
        assert_eq!(merged[0].command.as_deref(), Some("/opt/obscura"));
    }

    #[test]
    fn extension_and_engine_coexist_as_independent_opt_ins() {
        let merged = merge_builtin(Vec::new(), true, "obscura");
        assert_eq!(merged.len(), 2, "两个开关同时开启时各注入一条");
        assert_eq!(merged[0].name, BROWSER_PRESET_NAME);
        assert_eq!(merged[1].name, OBSCURA_PRESET_NAME);
    }
}
