//! JSON-RPC 端点：WebSocket 接入、方法分派与提示执行。
//!
//! 拆分结构见 docs/design/rust-file-split-plan.md：
//! - `types`   应用状态与会话覆盖类型
//! - `ws`      WebSocket 握手与消息循环
//! - `dispatch` 方法分派（按 RPC 前缀分域）
//! - `session` 会话创建与工作目录
//! - `prompt`  提示执行：主流程编排与判停
//! - `system_note` 写系统注记（让用户在图谱/历史里看见这轮为什么没回你）
//! - `command` 内置斜杠命令
//! - `overflow` 超窗降级重发（裁历史工具输出 → 压缩 → 交回原错误）
//! - `context_guard` 上下文占用度量与轮前自动压缩（按模型窗口百分比）
//! - `frames`  JSON-RPC 帧构造
//! - `intent`  第一方意图识别（旁路判定 → 只注入上下文；ADR 0018）

mod command;
mod command_consts;
pub(crate) mod context_guard;
mod dispatch;
mod frames;
pub(crate) mod intent;
mod model_check;
pub(crate) mod overflow;
mod prompt;
mod session;
mod session_fork;
mod session_rewind;
mod system_note;
mod tests;
mod types;
mod wake;
mod ws;

pub use types::{App, AppConfig, RunHandle, SessionOverride};
pub use wake::{deliver_pending, spawn_relay};
pub use ws::ws_handler;

pub(crate) use command::*;
pub(crate) use command_consts::*;
use dispatch::dispatch;
pub(crate) use frames::*;
pub(crate) use model_check::*;
pub(crate) use prompt::*;
pub(crate) use session::*;
pub(crate) use session_fork::*;
pub(crate) use session_rewind::*;
pub(crate) use system_note::*;
pub(crate) use types::*;
