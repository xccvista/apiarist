//! 编排调度器（15 §2–§9 的最小实现）。
//!
//! 定位：**确定性代码**负责调度、租约、预算、终态吸收与投递；**worker 执行**
//! 与 **LLM 语义核对**都由模型完成，但只通过 `submit_claim` / `finish_task`
//! 改状态，和人工 worker 走同一条路径。任务级核对先做机器硬判据；无可用核对模型时
//! `llm` 保持 `verifying` 挂起等待（不自动 pass），`command` 按退出码确定性裁定（ADR 0041）。合并窗口结束时每个项目只做**一次** LLM 概要核对
//! （`scheduler.verified`，modelCalls=1）；无 worker 或调用失败时降级为确定性
//! 记录（modelCalls=0）。窗口核对只产出摘要/建议，不改写任务终态；任务级语义核对
//! 仍记录在 `task.verified` / `task.failed`（harness=llm）。
//!
//! 时钟：调度 tick 500ms；合并窗口默认 1500ms（0–3000 可配）；
//! 租约 / 进度预算来自 scope 的 `budget_json`，默认 30s / 18s（15 §5）。
//!
//! 模块分工：
//! - `types`：`Orchestrator` 结构体与进程内状态；
//! - `consts`：调度 / 租约 / 窗口时间常量；
//! - `lifecycle`：构造、状态查询、启动调度循环与重启恢复；
//! - `tick`：单个 tick 与单 scope 推进（harness / 双时钟 / 并发 / join）；
//! - `dispatch`：worker 执行派发；
//! - `task_verify` / `verify_policy`：任务级核对派发、机器硬判据与重试退避（ADR 0041）；
//! - `isolation`：scope 级 worktree 隔离（ADR 0019 §3 遗留项）的执行前准备与收尾提交；
//! - `workspace_dir`：isolation=none 时 worker 交付目录的结构化命名与占坑分配；
//! - `gating`：DAG 依赖门控与失败传播（skipped）；
//! - `human`：D7 human 决策节点推进（awaiting_input 进入与超时放行）；
//! - `human_ask`：D7 ask 契约校验与分支模板解析（纯函数）；
//! - `verification`：合并窗口与窗口级单次语义核对；
//! - `outbox`：事件写入、outbox 投递与租约续期；
//! - `policy`：终态判定、验证阈值、预算夹紧等调度策略（纯函数）；
//! - `wake`：收敛唤醒的收敛侧（无收件人兜底；投递在 endpoint::wake）；
//! - `settle`：worker 执行结果收敛（产物落库、声明提交、终态事件；自 dispatch 纯搬移）。

mod consts;
pub mod dag;
mod dispatch;
mod gating;
mod human;
pub(crate) mod human_ask;
mod isolation;
mod lifecycle;
mod notify;
mod outbox;
mod policy;
mod settle;
pub mod task_spec;
mod task_verify;
#[cfg(test)]
mod tests;
mod tick;
mod types;
mod verification;
mod verify_policy;
mod wake;
mod workspace_dir;

pub(crate) use notify::status_zh;
pub use policy::budget_limits;
pub use types::Orchestrator;
