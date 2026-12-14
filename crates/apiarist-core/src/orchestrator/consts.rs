//! 编排调度器：时间常量。
//!
//! 时钟：调度 tick 500ms；合并窗口默认 1500ms（0–3000 可配）；
//! 租约 / 进度预算来自 scope 的 `budget_json`，默认 30s / 18s（15 §5）。

/// 调度 tick 间隔（毫秒）。
pub(super) const TICK_MS: i64 = 500;
/// 阶梯中 suspect / probe 的短租约（毫秒）。
pub(super) const PROBE_MS: i64 = 2_000;
/// 看门狗阶梯上限：normal → suspect → probe → cancel。
pub(super) const DEFAULT_LEASE_MS: i64 = 30_000;
pub(super) const DEFAULT_BUDGET_MS: i64 = 18_000;
pub(super) const DEFAULT_WINDOW_MS: i64 = 1_500;
