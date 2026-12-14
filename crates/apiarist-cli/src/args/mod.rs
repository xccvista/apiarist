//! clap 子命令定义：按命令域分文件，各文件用 `pub(crate) use *` 汇到 `args::` 根。
//!
//! - `command` 顶层 `Command` 与平台配置类小命令（chain/schedule/sandbox/settings/capability/write_intent）
//! - `records` 记录与资料域（inbox/audit/asset/knowledge）
//! - `orchestration` 编排与项目域（industry/project/orch/scope/task）
//! - `runtime` 运行时域（session/model/mcp/permission/events）

mod command;
pub(crate) use command::*;
mod records;
pub(crate) use records::*;
mod orchestration;
pub(crate) use orchestration::*;
mod runtime;
pub(crate) use runtime::*;
