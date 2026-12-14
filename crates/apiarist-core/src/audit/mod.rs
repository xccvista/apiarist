//! audit 模块根。

mod chain;
mod consts;
mod record;
#[cfg(test)]
mod tests;
mod types;

pub use chain::*;
/// 对外常量：CLI 导出审计时以 `apiarist_core::audit::CHAIN_GENESIS` 引用。
pub use consts::CHAIN_GENESIS;
pub use record::*;
pub use types::*;
