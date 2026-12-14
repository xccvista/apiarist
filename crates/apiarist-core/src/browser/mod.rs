//! browser：内置浏览器插件的能力位（联网浏览分层的入口）。
//!
//! 内核不内置浏览器：真正的浏览器工具按 `[browser]` 配置以 MCP 预设注入
//! （`engine = "obscura"` → obscura 原生 MCP；`extension = true` → Playwright
//! 扩展桥接），见 [`crate::mcp::config`]。本模块做三件事：
//! - [`manifest`]：静态治理抽屉卡片 + 分层引导命令（纯文本，渲染时不发 RPC）；
//! - [`asset`]：幂等能力位注册（口径对齐 worktree 的 asset）；
//! - [`tool_summary`]：obscura 已连接时向本轮 system 注入工具摘要
//!   （让模型知道当前环境可用的浏览器工具清单）。
//!
//! 为什么是独立顶层模块：能力位与 MCP 注入是两条独立的线——卡片常驻可见，
//! 工具按配置 opt-in；后续浏览器引擎的探测 / 接入层也落在这里。

pub mod asset;
pub mod manifest;
pub mod tool_summary;

pub use asset::ensure_browser_capability;

#[cfg(test)]
mod tests;
