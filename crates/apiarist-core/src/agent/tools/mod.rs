//! 工具批执行：**主会话与编排 worker 共用的唯一一份**。
//!
//! # 为什么工具执行也要共用
//!
//! 「禁用工具在 `tools::execute` 之前拦截、因而零审计」这条不变量此前只写在 worker
//! 侧（`worker/loop_chat/tool_run.rs`），主会话侧没有禁用集所以看不出问题。两条路径
//! 各自维护拦截点，禁用集与拒绝文案迟早漂移——漂移的方向通常是「拦晚一步」，
//! 于是本该零审计的调用先执行了再被拒，审计已经落库。
//!
//! 差异全部收进 [`TurnPolicy`]：免审批（`audit_only`）、禁用集（`deny_tools`）。
//! 「发不发 UI 帧」是假差异——worker 传的是接收端已 drop 的通道，发帧即对端消失。
//!
//! 落库与发帧也在这里：两条路径的 `tool_json` 形态本来就一样（`toolCallId` /
//! `name` / `arguments` / `ok` / `images`），分开维护只会漂。

// A5 卡2：执行主体拆入 `batch`（只读段切分 + 并行/串行执行 + 落库发帧），用例在 `tests/`。
mod batch;

#[cfg(test)]
mod tests;

pub(crate) use batch::{record_tool_result, run_tool_batch, ToolBatch};
