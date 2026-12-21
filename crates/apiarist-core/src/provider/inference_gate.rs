//! 进程级模型并发闸门（模型目录 ADR 0040；把 ADR 0035 的 fleet 语义通用化为规则）。
//!
//! 规则由运维配置按端点声明，并归入 `concurrency_group`：
//! - `exclusive_model = true`：同组同一时刻只允许一个模型在途，换模型要等在途归零；
//! - 每个模型自己的 `max_concurrency`：同模型在途达到上限后排队；
//! - 未注册规则的端点按保守默认（独立组、不轮转、上限 1）串行放行。
//!
//! 闸门按稳定的并发组名分桶（未配置时退回归一化 `base_url`），不感知部署软件。
//! `provider::stream_checked` 在发 HTTP 请求前取 permit，并把 permit 移入解析 SSE
//! 的后台任务，直到流结束（或任务退出）才释放。

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use tokio::sync::Notify;

use crate::sync_ext::MutexExt;

/// 单条并发规则（按 `base_url` 注册，匹配时忽略末尾 `/`）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConcurrencyRule {
    /// 互斥组名：同组共享 `exclusive_model` 与闸门计数。
    pub group: String,
    /// 组内同一时刻是否只允许一个模型在途。
    pub exclusive_model: bool,
    /// 未在 `model_limits` 中声明的模型的并发上限。
    pub default_max_concurrency: usize,
    /// 模型名 → 该模型同时可并发的请求数上限。
    pub model_limits: HashMap<String, usize>,
}

impl ConcurrencyRule {
    pub fn model_limit(&self, model: &str) -> usize {
        self.model_limits
            .get(model)
            .copied()
            .unwrap_or(self.default_max_concurrency)
            .max(1)
    }
}

#[derive(Default)]
struct GateState {
    /// 各模型当前在途数；为空表示空闲。
    counts: HashMap<String, usize>,
}

struct ModelGate {
    state: Mutex<GateState>,
    notify: Notify,
}

/// 持有期间占用一个模型并发名额；drop 时归还并在需要时唤醒排队者。
pub(crate) struct GatePermit {
    gate: Arc<ModelGate>,
    model: String,
}

impl ModelGate {
    fn new() -> Self {
        Self {
            state: Mutex::new(GateState::default()),
            notify: Notify::new(),
        }
    }

    fn can_enter(state: &GateState, model: &str, exclusive: bool, limit: usize) -> bool {
        let same = state.counts.get(model).copied().unwrap_or(0);
        if same >= limit {
            return false;
        }
        if !exclusive {
            return true;
        }
        // 互斥组：只有在途全部属于本模型（或空闲）时才允许进入。
        state.counts.is_empty() || (state.counts.len() == 1 && same > 0)
    }

    async fn acquire(self: &Arc<Self>, model: &str, exclusive: bool, limit: usize) -> GatePermit {
        let limit = limit.max(1);
        loop {
            // 先注册 waiter 再查状态，避免检查与 await 之间漏掉 release 的唤醒。
            let notified = self.notify.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let mut state = self.state.lock_recover();
                if Self::can_enter(&state, model, exclusive, limit) {
                    *state.counts.entry(model.to_string()).or_insert(0) += 1;
                    return GatePermit {
                        gate: Arc::clone(self),
                        model: model.to_string(),
                    };
                }
            }
            notified.await;
        }
    }

    fn release(&self, model: &str) {
        {
            let mut state = self.state.lock_recover();
            if let Some(n) = state.counts.get_mut(model) {
                *n = n.saturating_sub(1);
                if *n == 0 {
                    state.counts.remove(model);
                }
            }
        }
        self.notify.notify_waiters();
    }
}

impl Drop for GatePermit {
    fn drop(&mut self) {
        self.gate.release(&self.model);
    }
}

fn normalize_base(base_url: &str) -> String {
    base_url.trim_end_matches('/').to_string()
}

fn rule_map() -> &'static Mutex<HashMap<String, ConcurrencyRule>> {
    static RULES: OnceLock<Mutex<HashMap<String, ConcurrencyRule>>> = OnceLock::new();
    RULES.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 注册（或覆盖）某个 `base_url` 的并发规则。内核启动时由配置加载调用；测试亦可直接调用。
pub fn configure_concurrency(base_url: &str, rule: ConcurrencyRule) {
    rule_map()
        .lock_recover()
        .insert(normalize_base(base_url), rule);
}

/// 清空全部并发规则（测试隔离用）。
pub fn reset_concurrency_rules() {
    rule_map().lock_recover().clear();
}

fn rule_for(base_url: &str) -> ConcurrencyRule {
    if let Some(rule) = rule_map()
        .lock_recover()
        .get(&normalize_base(base_url))
        .cloned()
    {
        return rule;
    }
    // 未配置：按 base_url 独立成组、不轮转、并发上限 1（保守串行）。
    ConcurrencyRule {
        group: normalize_base(base_url),
        exclusive_model: false,
        default_max_concurrency: 1,
        model_limits: HashMap::new(),
    }
}

fn gate_for(group: &str) -> Arc<ModelGate> {
    static GATES: OnceLock<Mutex<HashMap<String, Arc<ModelGate>>>> = OnceLock::new();
    GATES
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock_recover()
        .entry(group.to_string())
        .or_insert_with(|| Arc::new(ModelGate::new()))
        .clone()
}

/// 等待并占住该端点当前可用并发名额；调用方负责让 permit 活到流真正结束。
pub(crate) async fn acquire(base_url: &str, model: &str) -> GatePermit {
    let rule = rule_for(base_url);
    let limit = rule.model_limit(model);
    gate_for(&rule.group)
        .acquire(model, rule.exclusive_model, limit)
        .await
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[tokio::test]
    async fn same_model_respects_declared_limit() {
        let gate = Arc::new(ModelGate::new());
        let mut permits = Vec::new();
        for _ in 0..8 {
            permits.push(gate.acquire("model-a", true, 8).await);
        }

        let overflow =
            tokio::time::timeout(Duration::from_millis(80), gate.acquire("model-a", true, 8)).await;
        assert!(overflow.is_err(), "第 9 条同模型请求必须等待空闲名额");

        drop(permits.pop());
        let extra = tokio::time::timeout(Duration::from_secs(1), gate.acquire("model-a", true, 8))
            .await
            .expect("释放一个 permit 后第 9 条应获准进入");
        drop(extra);
        drop(permits);
    }

    #[tokio::test]
    async fn exclusive_group_blocks_other_model_until_drained() {
        let gate = Arc::new(ModelGate::new());
        let first = gate.acquire("model-a", true, 4).await;
        let second = gate.acquire("model-a", true, 4).await;

        let blocked =
            tokio::time::timeout(Duration::from_millis(80), gate.acquire("model-b", true, 4)).await;
        assert!(blocked.is_err(), "互斥组里另一模型必须等待当前模型排空");

        drop(first);
        let still_blocked =
            tokio::time::timeout(Duration::from_millis(80), gate.acquire("model-b", true, 4)).await;
        assert!(still_blocked.is_err(), "当前模型仍有在途请求时不得切换模型");

        drop(second);
        let switched =
            tokio::time::timeout(Duration::from_secs(1), gate.acquire("model-b", true, 4))
                .await
                .expect("当前模型排空后另一模型应获准进入");
        drop(switched);
    }

    #[tokio::test]
    async fn non_exclusive_group_enforces_per_model_limits_independently() {
        let gate = Arc::new(ModelGate::new());
        let a1 = gate.acquire("model-a", false, 2).await;
        let a2 = gate.acquire("model-a", false, 2).await;
        let b1 = tokio::time::timeout(Duration::from_millis(80), gate.acquire("model-b", false, 1))
            .await
            .expect("非互斥组里另一模型不应被阻塞");
        let a_overflow =
            tokio::time::timeout(Duration::from_millis(80), gate.acquire("model-a", false, 2))
                .await;
        assert!(a_overflow.is_err(), "model-a 自己达到上限后必须排队");
        drop(a1);
        drop(a2);
        drop(b1);
    }

    #[test]
    fn registered_rule_uses_per_model_limits_and_default_one() {
        reset_concurrency_rules();
        let rule = ConcurrencyRule {
            group: "group-58".to_string(),
            exclusive_model: true,
            default_max_concurrency: 1,
            model_limits: HashMap::from([("model-a".to_string(), 8usize)]),
        };
        configure_concurrency("http://10.0.0.58:8000/v1/", rule);
        let loaded = rule_for("http://10.0.0.58:8000/v1");
        assert_eq!(loaded.group, "group-58");
        assert!(loaded.exclusive_model);
        assert_eq!(loaded.model_limit("model-a"), 8);
        assert_eq!(loaded.model_limit("undeclared"), 1, "未声明模型用保守缺省");
        let unregistered = rule_for("http://10.0.0.99:1/v1");
        assert_eq!(unregistered.default_max_concurrency, 1);
        assert!(!unregistered.exclusive_model);
        reset_concurrency_rules();
    }
}
