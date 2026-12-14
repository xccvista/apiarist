//! 文件系统工具模块根。

mod archive;
pub mod edit;
mod gate;
mod paths;
mod read;
#[cfg(test)]
mod tests;
mod write;

pub(crate) use archive::*;
// gate_fs 已收窄到 pub(in crate::tools)（对齐 Authz 可见性），re-export 随之收窄，
// 否则 pub mod fs 提升后 private_interfaces / unused_imports 两个 lint 都会炸。
pub(in crate::tools) use gate::*;
pub(crate) use paths::*;
pub(crate) use read::*;
pub(crate) use write::*;
