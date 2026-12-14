//! edit_file 编辑内核（MC3 精确梯 × MC4 受控模糊回退）：apply / atomic / guard /
//! matcher / messages / normalize 为无 IO 纯函数层；工具主体（gate_fs / 授权 /
//! 快照 / 审计 / 分发）在 `tool`，已由 MC5c 接入 `tools::execute`。

pub mod apply;
pub mod atomic;
pub mod guard;
pub mod matcher;
pub mod messages;
pub mod normalize;
pub(crate) mod tool;

#[cfg(test)]
mod tests;
