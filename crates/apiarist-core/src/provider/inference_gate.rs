//! 进程级模型 fleet 闸门（ADR 0035，修订 ADR 0033 D3）。
//!
//! 本机通过 radiance 的 fleet（轮转）模式部署 `qwen3.8-27b` 与
//! `qwen4-35b-a3b-iq8r`：同一网关任意时刻只允许一个模型在途——混用两个模型
//! 会触发轮转；同一模型的波次内调用可并发，radiance 服务上限为 8 并发。
//! 闸门按 `base_url` 分别计数，当前模型在途请求归零后才允许另一个模型进入。
//!
//! `provider::stream_checked` 在发 HTTP 请求前取 permit，并把 permit 移入
//! 解析 SSE 的后台任务，直到流结束（或任务退出）才释放——只在拿到响应头时
//! 释放不够，服务端此时仍在生成。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use tokio::sync::Notify;

use crate::sync_ext::MutexExt;

/// radiance fleet 服务的同模型并发上限；apiarist 侧的 scope/策略上限可能更小。
pub(crate) const FLEET_MAX_CONCURRENCY: usize = 8;

#[derive(Default)]
struct GateState {
    active_model: Option<String>,
    in_flight: usize,
}

struct FleetGate {
    state: Mutex<GateState>,
    notify: Notify,
}

/// 持有期间占用一个模型并发名额；drop 时归还并在需要时唤醒排队者。
pub(crate) struct FleetPermit {
    gate: Arc<FleetGate>,
}

impl FleetGate {
    fn new() -> Self {
        Self {
            state: Mutex::new(GateState::default()),
            notify: Notify::new(),
        }
    }

    async fn acquire(self: &Arc<Self>, model: &str) -> FleetPermit {
        loop {
            // 先注册 waiter 再查状态，避免检查与 await 之间漏掉 release 的唤醒。
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let mut state = self.state.lock_recover();
                if state.in_flight == 0 {
                    state.active_model = Some(model.to_string());
                    state.in_flight = 1;
                    return FleetPermit {
                        gate: Arc::clone(self),
                    };
                }
                if state.active_model.as_deref() == Some(model)
                    && state.in_flight < FLEET_MAX_CONCURRENCY
                {
                    state.in_flight += 1;
                    return FleetPermit {
                        gate: Arc::clone(self),
                    };
                }
            }
            notified.await;
        }
    }

    fn release(&self) {
        {
            let mut state = self.state.lock_recover();
            state.in_flight = state.in_flight.saturating_sub(1);
            if state.in_flight == 0 {
                state.active_model = None;
            }
        }
        self.notify.notify_waiters();
    }
}

impl Drop for FleetPermit {
    fn drop(&mut self) {
        self.gate.release();
    }
}

fn gate_for(base_url: &str) -> Arc<FleetGate> {
    static GATES: OnceLock<Mutex<HashMap<String, Arc<FleetGate>>>> = OnceLock::new();
    let key = base_url.trim_end_matches('/').to_string();
    GATES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock_recover()
        .entry(key)
        .or_insert_with(|| Arc::new(FleetGate::new()))
        .clone()
}

/// 等待并占住该网关当前波次的模型名额；调用方负责让 permit 活到流真正结束。
pub(crate) async fn acquire(base_url: &str, model: &str) -> FleetPermit {
    gate_for(base_url).acquire(model).await
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn same_model_allows_eight_concurrent_permits() {
        let gate = Arc::new(FleetGate::new());
        let mut permits = Vec::new();
        for _ in 0..FLEET_MAX_CONCURRENCY {
            permits.push(gate.acquire("qwen4-35b-a3b-iq8r").await);
        }

        let overflow = tokio::time::timeout(
            Duration::from_millis(80),
            gate.acquire("qwen4-35b-a3b-iq8r"),
        )
        .await;
        assert!(overflow.is_err(), "第 9 条同模型请求必须等待空闲槽位");

        drop(permits.pop());
        let extra =
            tokio::time::timeout(Duration::from_secs(1), gate.acquire("qwen4-35b-a3b-iq8r"))
                .await
                .expect("释放一个 permit 后第 9 条应获准进入");
        drop(extra);
        drop(permits);
    }

    #[tokio::test]
    async fn different_model_waits_until_active_model_drains() {
        let gate = Arc::new(FleetGate::new());
        let first = gate.acquire("qwen4-35b-a3b-iq8r").await;
        let second = gate.acquire("qwen4-35b-a3b-iq8r").await;

        let blocked =
            tokio::time::timeout(Duration::from_millis(80), gate.acquire("qwen3.8-27b")).await;
        assert!(blocked.is_err(), "另一模型必须等待当前模型在途归零");

        drop(first);
        let still_blocked =
            tokio::time::timeout(Duration::from_millis(80), gate.acquire("qwen3.8-27b")).await;
        assert!(still_blocked.is_err(), "当前模型仍有在途请求时不得切换模型");

        drop(second);
        let switched = tokio::time::timeout(Duration::from_secs(1), gate.acquire("qwen3.8-27b"))
            .await
            .expect("当前模型排空后另一模型应获准进入");
        let back_blocked = tokio::time::timeout(
            Duration::from_millis(80),
            gate.acquire("qwen4-35b-a3b-iq8r"),
        )
        .await;
        assert!(back_blocked.is_err(), "新模型在途期间不得切回旧模型");
        drop(switched);
    }

    #[tokio::test]
    async fn separate_gateways_have_independent_model_waves() {
        let first_gateway = Arc::new(FleetGate::new());
        let second_gateway = Arc::new(FleetGate::new());
        let active = first_gateway.acquire("qwen4-35b-a3b-iq8r").await;

        let other = tokio::time::timeout(
            Duration::from_secs(1),
            second_gateway.acquire("qwen3.8-27b"),
        )
        .await
        .expect("不同网关互不阻塞");
        drop(other);
        drop(active);
    }
}
