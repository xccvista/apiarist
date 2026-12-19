//! loopback 通道上的 JSON-RPC 客户端。
//!
//! CLI 与原生视图（L3）走**同一条** loopback WebSocket 通道、**同一套**协议
//! （[ADR 0003](../../../decisions/0003-native-gui-and-reference-only.md)「ACP 单通道」）。
//! 本模块是这条通道唯一的客户端实现：
//!
//! - [`Client`]：请求/响应式，一次一个请求，供 CLI 用；
//! - [`EventClient`]：事件驱动式，后台线程维持长连接、UI 线程收事件，供 GUI 用。
//!
//! 两种形态共用同一个握手（首帧 `initialize` 携带 token，token 不进 URL）与同一套方法名。
//!
//! 模块分工：
//! - `endpoint`：端点发现、端口探测、内核可执行文件定位；
//! - `job`：Windows Job Object，把内核及其子孙进程绑定到视图进程；
//! - `guard`：`KernelGuard` 生命周期绑定与优雅停机请求；
//! - `ensure`：内核缺失时自动拉起并等待端口就绪；
//! - `rpc`：请求/响应式 [`Client`]；
//! - `connection`：WebSocket 连接类型、重连退避、握手与单连接循环；
//! - `event`：事件驱动 [`EventClient`] 与 [`KernelEvent`]；
//! - `kernel`：视图侧依赖面 [`KernelClient`]，供无头测试注入假实现。

mod connection;
mod endpoint;
mod ensure;
mod event;
mod guard;
#[cfg(windows)]
mod job;
mod kernel;
mod rpc;
#[cfg(test)]
mod tests;

pub use endpoint::endpoint_info;
pub use ensure::ensure_kernel;
pub use event::{EventClient, KernelEvent};
pub use guard::KernelGuard;
pub use kernel::KernelClient;
pub use rpc::{Client, TransportError};
