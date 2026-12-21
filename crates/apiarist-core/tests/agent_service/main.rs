//! 对外 Agent 服务集成测试：真实内核（随机端口 WS）+ 真实 Store + 假 OpenAI Provider。

mod control_and_limits;
mod event_window_probe;
mod fault_proxy;
mod harness;
mod idempotency_recovery;
mod knowledge_flow;
mod knowledge_propose_recovery;
mod knowledge_seed;
mod local_only_and_roles;
mod mock_provider;
mod model_events_budget;
mod model_events_push;
mod partial_workflow_recovery;
mod policy_and_queries;
mod scope_partial_failure;
mod stale_takeover;
mod task_visibility;
mod timing_and_pause_faults;
mod transport_faults;
mod workflow_admission;
mod workflow_lifecycle;
mod workflow_result_budget;
