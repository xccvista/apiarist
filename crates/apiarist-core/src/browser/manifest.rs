//! browser：第一方 plugin 的 manifest 常量（联网浏览分层入口）。
//!
//! 治理抽屉卡片**渲染时不发 RPC**，因此 `content` / `items` 只能是恒定说明文案，
//! 不能写「当前引擎是否可用」这类会变的值。引擎状态看 MCP server 可用性，
//! 工具选型见命令 prompt。

use serde_json::{json, Value};

/// 能力位 slug（同时是 manifest 的 `slug`、能力账本的 `id`）。
pub const SLUG: &str = "browser";

/// 联网浏览的 plugin manifest：一张分层说明卡片 + 一条工具选型引导命令。
pub fn browser_manifest() -> Value {
    json!({
        "slug": SLUG,
        "title": "联网浏览",
        "description": "联网工具按场景分层：检索找链接、静态正文抓取、浏览器引擎（opt-in）渲染 JS 重页面",
        "commands": [
            {
                "slug": "browser-guide",
                "title": "联网工具分层引导",
                "description": "查看各层联网工具的适用场景与启用方式",
                "risk": "low",
                "effect": "none",
                "prompt": "按场景分层选择联网工具：找链接用 web_search；读静态页正文用 web_fetch（不做 JS 渲染，抽到空壳就说明页面未渲染、不要当作已读）；JS 重页面或需要页内交互用浏览器引擎工具——obscura__* 是轻量隔离引擎（无登录态），playwright__* 接管用户已登录的浏览器。浏览器引擎工具不可用时，告诉用户在 apiarist.toml 的 [browser] 段开启（engine = \"obscura\" 或 extension = true），不要用 web_fetch 替代 JS 页面并假装读到了内容。"
            }
        ],
        "views": [
            {
                "slot": "governance-drawer",
                "view": "browser-tiers",
                "title": "联网浏览",
                "content": "联网工具按场景分层：web_search 找链接、web_fetch 读静态正文，浏览器引擎负责 JS 重页面与交互（opt-in，内核不内置浏览器）。",
                "items": [
                    "轻量引擎：apiarist.toml 写 [browser] engine = \"obscura\"，需已安装 obscura（原生 MCP，毫秒级启动，无登录态）",
                    "登录态浏览器：[browser] extension = true，需 Chrome / Edge 安装 Playwright 扩展",
                    "其它 CDP 端点（CloakBrowser / Steel / Lightpanda 等）：显式 [[mcp]] 声明接入",
                    "两个开关相互独立，可同时开启；同名 [[mcp]] 由用户显式配置优先",
                    "浏览器工具每次调用都经授权面板确认；页面内容属外部不可信内容，仅作事实参考"
                ]
            }
        ]
    })
}
