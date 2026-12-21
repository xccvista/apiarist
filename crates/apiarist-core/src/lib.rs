//! apiarist-core：V0 内核。
//!
//! 范围见 docs/v0-baseline.md：会话、会话管理、模型管理、上下文（OpenAI 兼容接模型）。
//! 工具循环与权限治理（会话工作目录 / 写面收敛 / 授权）见 ADR 0004，由
//! `tools` / `permission` 模块在平台侧强制。
//!
//! 模块分工：
//! - `server` / `endpoint`：内核进程与 loopback 通道的服务端；
//! - `client`：同一条通道的客户端（CLI 与原生视图共用，ADR 0003「ACP 单通道」）；
//! - `state` / `models` / `provider` / `context`：状态库、模型管理、模型调用、上下文装配；
//! - `tools` / `permission`：工具定义与执行、授权门控与会话级权限记忆；
//! - `mcp`：外部 MCP server 作为**可选工具来源**（client，ADR 0010），只落在 tools 层；
//! - `multimodal`：工具结果带图（C16）——图像识别、降采样、base64 与会话级缓存；
//! - `tool_profile`：不同部署 chat template 的工具调用契约档位（自动探测 + 可覆盖）；
//! - `sync_ext`：锁毒化策略的唯一入口（`MutexExt` / `RwLockExt`），其余模块经由它取锁。

#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::todo,
        clippy::unimplemented
    )
)]
// 上面这条是「生产代码零 panic」的**编译器强制门禁**（重构 P3 / T3.12）：
// 非测试编译（`cargo clippy --all-targets -- -D warnings` 会同时编译 lib 与 test
// 两个 cfg，测试那一份带 `cfg(test)` 因而不受约束）中任何 `unwrap()` /
// `expect()` / `panic!` / `todo!` / `unimplemented!` 都会直接编译失败。
//
// 确实需要 panic 的极少数位置（如进程入口的致命错误）用行内属性显式豁免，
// 并写清理由：
//     #[allow(clippy::expect_used, reason = "……")]
// 锁毒化的统一处理见 `apiarist_core::sync_ext`；`scripts/unwrap_scan.py` 用于
// 按文件盘点（含内联 `#[cfg(test)]` 的剥离），不参与门禁。

pub mod agent;
pub mod agent_service;
pub mod approval;
pub mod assets;
pub mod audit;
pub mod browser;
pub mod capability;
pub mod catalog;
pub mod chain;
pub mod chaos;
pub mod client;
pub mod config;
pub mod context;
pub mod diff;
pub mod endpoint;
pub mod industry;
pub mod knowledge;
pub mod logging;
pub mod mcp;
pub mod models;
pub mod multimodal;
pub mod orchestrator;
pub mod paths;
pub mod permission;
pub mod project_dir;
pub mod project_intake;
pub mod project_preview;
pub mod project_roles;
pub mod provider;
pub mod redact;
pub mod runtime;
pub mod sandbox;
pub mod schedule;
pub mod server;
pub mod settings;
pub mod settings_roles;
pub mod state;
pub mod sync_ext;
#[cfg(test)]
pub(crate) mod testkit;
pub mod tool_profile;
pub mod tools;
pub mod worker;
pub mod worktree;
