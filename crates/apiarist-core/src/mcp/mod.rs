//! MCP client：把外部 MCP server 的工具接进 apiarist 现有工具循环。
//!
//! 裁定见 [ADR 0010](../../../docs/decisions/0010-mcp-client-integration.md)：
//! dual-era（默认 auto）、`rmcp 3.9.0`、V1 只上 stdio、每次询问 + 单工具会话记忆、
//! pin 自 v15 起落库（跨重启发现定义漂移）、不支持 MRTR / elicitation。
//!
//! 边界（必须随实现一并引用）：MCP server 是**独立进程**，能力不受 `tools::gate_fs`
//! 与会话工作目录约束，获批后可读写目录外、读环境变量、发起网络请求。本模块验证的是
//! 「协议与内核行为」，**不是隔离强度**；授权回答的是「这次要不要问」，不是「进程能做什么」。
//!
//! 配置在 `apiarist.toml` 的 `[[mcp]]`，结果落既有 `messages` 表，管理端点沿用
//! `_apiarist/mcp/*`；v15 起 pin 指纹落 `mcp_pins` 表（唯一新增表）。

pub mod config;
pub mod convert;
pub mod registry;
pub mod schema;
pub mod transport;

pub use config::McpServerConfig;
pub use registry::{LeaseGuard, McpRegistry, McpToolRef};
