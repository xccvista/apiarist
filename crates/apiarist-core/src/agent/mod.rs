//! agent 执行引擎：主会话与编排 worker 共用的唯一一份循环代码。
//!
//! # 为什么要有这个模块
//!
//! 在它之前，「跑一轮 agent」这件事有**两份实现**：主会话的 `endpoint::prompt`
//! 与编排 worker 的 `worker::loop_chat`。worker 那份是从主会话抄过去的副本，
//! 而副本会漂移——它抄漏了 `finish` 与 `interrupted` 两个返回字段，于是 worker
//! 根本无从知道「这一轮是被 `max_tokens` 截断的」，而那恰恰是它判停唯一需要的
//! 信号；它的收集期也不响应取消，只能在轮边界感知。
//!
//! 裁定（2026-12-08 用户）：**worker 与主 agent 本质一样，都是一等公民**。
//! 会话都写入 store，执行能力用同一份代码，差异全部收进策略参数，
//! 循环体内不出现 `if worker`。
//!
//! # 边界
//!
//! 本模块只管「一轮 agent 怎么跑」。以下**刻意留在各自的适配层**，沉进来就会
//! 破坏既有行为：
//!
//! - 主会话的准入 / 斜杠命令 / 意图注入 / 会话自动改名 / `status == "ended"` 守卫；
//! - worker 的任务卡组装与 `Completion → TaskResult` 转换。
//!
//! 适配层把各自特有的输入解析成统一的轮次请求，再调 `run_turn`，
//! 最后把结果翻译回自己的返回形态。

pub(crate) mod liveness;
pub mod policy;
pub mod round;
pub mod runtime;
pub(crate) mod tools;
pub(crate) mod turn;
pub(crate) mod window;

#[cfg(test)]
mod round_tests;

/// `AgentRuntime` 与 `App` 一样是公开面：它是「主会话与 worker 共用的执行依赖」，
/// 集成测试也要能构造它来搭 `App`。执行原语（`run_turn` / `run_one` 等）保持
/// `pub(crate)`——它们是内部实现，不是对外契约。
pub use runtime::{AgentRuntime, ProviderOverrides};
pub(crate) use turn::run_turn;
