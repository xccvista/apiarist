//! chain 模块根。

mod consts;
mod project;
pub mod requirement;
mod requirements;
mod segments;
mod session;
pub(crate) mod source;
#[cfg(test)]
mod tests;
mod types;

/// 对外常量：视图与 CLI 以 `apiarist_core::chain::SEGMENTS` 引用固定 8 段定义。
pub use consts::SEGMENTS;
pub use project::*;
pub use requirements::*;
pub(crate) use segments::*;
pub use session::*;
pub(crate) use types::*;
