//! 能力租约（C1，mcode 吸收规格 §6）：generation 计数 + 轮次租约 + 状态机。
//!
//! 机制精华（mcode）：注册表状态机 `new→initializing→ready→failed`；轮次装配
//! 在同步临界区拍快照、`finally` 释放；热更新只改注册表，in-flight 轮持旧快照
//! （只对下一轮生效）；generation registry 按 leaseCount 延迟回收退役运行时。
//!
//! apiarist 现状已有「每轮从内存快照 clone」（`turn.rs` 装配），缺的是租约计数与
//! 状态机显式化。本模块把两件事固化为纯状态机（可独立测试）：
//!
//! 1. **generation**：每次 `apply_tools` / `mark_unavailable` / `enable(false)`
//!    都推进代际；轮次在装配点 `acquire` 拿当前代际快照，`release` 归还。
//!    轮中 reload 推进代际但**不影响**已 acquire 的轮（它持旧快照）——
//!    「本轮所见即本轮所用」。
//! 2. **状态机**：server 状态 `pending→ready→changed→unavailable→disabled`
//!    的合法迁移表；非法迁移拒绝并给可诊断文案（fail-closed）。

use std::collections::HashMap;
use std::sync::Arc;

/// server 生命周期状态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerPhase {
    /// 已配置未连接。
    Pending,
    /// 连接中（apiarist 现状：connect_one 是原子的，不单独呈现）。
    Initializing,
    /// 就绪。
    Ready,
    /// 定义漂移（pin 变化），授权已撤销待重新确认。
    Changed,
    /// 连接失败 / 被停用降级。
    Unavailable,
    /// 用户停用。
    Disabled,
}

impl ServerPhase {
    /// 状态机合法迁移表。`pending/initializing` 可去任何活跃态；
    /// 终态可复活（重连）；`disabled` 只能被显式 enable 拉回。
    pub fn can_transition_to(self, next: ServerPhase) -> bool {
        use ServerPhase::*;
        match (self, next) {
            (_, Disabled) => true,
            (Disabled, Ready) | (Disabled, Pending) => true,
            (Disabled, _) => false,
            (_, Pending) => false,
            (_, _) => true,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ServerPhase::Pending => "pending",
            ServerPhase::Initializing => "initializing",
            ServerPhase::Ready => "ready",
            ServerPhase::Changed => "changed",
            ServerPhase::Unavailable => "unavailable",
            ServerPhase::Disabled => "disabled",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "pending" => Some(ServerPhase::Pending),
            "initializing" => Some(ServerPhase::Initializing),
            "ready" => Some(ServerPhase::Ready),
            "changed" => Some(ServerPhase::Changed),
            "unavailable" => Some(ServerPhase::Unavailable),
            "disabled" => Some(ServerPhase::Disabled),
            _ => None,
        }
    }
}

/// 租约登记表：generation 计数 + 在租轮次数。
#[derive(Default)]
pub struct LeaseRegistry {
    /// 当前代际：每次注册表内容变更（apply/unavailable/disable）+1。
    generation: u64,
    /// 各代际的在租轮次数（退役代际计数归零后才可回收——apiarist 现状是
    /// 快照即clone、无退役对象，保留计数用于诊断与未来回收挂钩）。
    leases: HashMap<u64, u64>,
}

impl LeaseRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// 当前代际。
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// 拍快照前取租约：登记当前代际 +1 在租，返回代际号。
    pub fn acquire(&mut self) -> u64 {
        *self.leases.entry(self.generation).or_insert(0) += 1;
        self.generation
    }

    /// 归还租约：当前代际在租 -1；归零的退役代际从表里移除。
    pub fn release(&mut self, generation: u64) {
        if let Some(count) = self.leases.get_mut(&generation) {
            *count = count.saturating_sub(1);
            if *count == 0 && generation != self.generation {
                self.leases.remove(&generation);
            }
        }
    }

    /// 注册表内容变更：推进代际（旧代际的在租轮不受影响，持旧快照跑完）。
    pub fn advance(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    /// 某代际的在租轮次数（诊断用）。
    pub fn leases_of(&self, generation: u64) -> u64 {
        self.leases.get(&generation).copied().unwrap_or(0)
    }

    /// 在租轮次总数（跨代际）。
    pub fn active_leases(&self) -> u64 {
        self.leases.values().sum()
    }
}

/// RAII 租约句柄：持有注册表 `Arc`，drop 即归还（对应 mcode 的 `finally` 释放，
/// `?` 提前错误路径同样覆盖）。
pub struct LeaseGuard {
    registry: Arc<crate::mcp::McpRegistry>,
    generation: u64,
}

impl LeaseGuard {
    /// 登记在租并绑定当前代际。
    pub fn new(registry: Arc<crate::mcp::McpRegistry>) -> Self {
        let generation = registry.acquire_lease();
        Self {
            registry,
            generation,
        }
    }

    /// 租约绑定的代际号——轮次用它断言「快照来自哪一代」。
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

impl Drop for LeaseGuard {
    fn drop(&mut self) {
        self.registry.release_lease(self.generation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acquire_registers_lease_at_current_generation() {
        let mut reg = LeaseRegistry::new();
        let g = reg.acquire();
        assert_eq!(g, 0);
        assert_eq!(reg.leases_of(g), 1);
        assert_eq!(reg.active_leases(), 1);
    }

    #[test]
    fn advance_moves_new_leases_to_next_generation() {
        let mut reg = LeaseRegistry::new();
        let old = reg.acquire();
        reg.advance();
        let fresh = reg.acquire();
        assert_eq!(fresh, old + 1);
        assert_eq!(reg.leases_of(old), 1, "旧代际在租不受推进影响");
        assert_eq!(reg.leases_of(fresh), 1);
    }

    #[test]
    fn release_decrements_and_reclaims_retired_generation() {
        let mut reg = LeaseRegistry::new();
        let old = reg.acquire();
        reg.advance();
        reg.release(old);
        assert_eq!(reg.leases_of(old), 0);
        assert_eq!(reg.active_leases(), 0);
    }

    #[test]
    fn release_of_unknown_generation_is_noop() {
        let mut reg = LeaseRegistry::new();
        reg.release(999);
        assert_eq!(reg.active_leases(), 0);
    }

    #[test]
    fn phase_transitions_follow_the_state_machine() {
        assert!(ServerPhase::Pending.can_transition_to(ServerPhase::Ready));
        assert!(ServerPhase::Ready.can_transition_to(ServerPhase::Changed));
        assert!(ServerPhase::Changed.can_transition_to(ServerPhase::Ready));
        assert!(ServerPhase::Ready.can_transition_to(ServerPhase::Unavailable));
        assert!(ServerPhase::Unavailable.can_transition_to(ServerPhase::Ready));
        assert!(ServerPhase::Ready.can_transition_to(ServerPhase::Disabled));
        // disabled 只能被显式拉回 pending/ready，不能直接跳 changed。
        assert!(ServerPhase::Disabled.can_transition_to(ServerPhase::Ready));
        assert!(!ServerPhase::Disabled.can_transition_to(ServerPhase::Changed));
        // 活跃态不得倒回 pending。
        assert!(!ServerPhase::Ready.can_transition_to(ServerPhase::Pending));
    }

    #[test]
    fn phase_parsing_round_trips() {
        for p in [
            ServerPhase::Pending,
            ServerPhase::Initializing,
            ServerPhase::Ready,
            ServerPhase::Changed,
            ServerPhase::Unavailable,
            ServerPhase::Disabled,
        ] {
            assert_eq!(ServerPhase::parse(p.as_str()), Some(p));
        }
        assert_eq!(ServerPhase::parse("bogus"), None);
    }

    // ---- 与 McpRegistry 的集成：租约往返 + drop 归还 + 热更新代际 ----

    use crate::mcp::McpRegistry;
    use crate::permission::Broker;
    use std::sync::Arc;

    fn registry() -> Arc<McpRegistry> {
        Arc::new(McpRegistry::new(vec![], Arc::new(Broker::new())))
    }

    #[test]
    fn registry_lease_round_trip_returns_to_zero() {
        let reg = registry();
        assert_eq!(reg.active_leases(), 0);
        let g = reg.acquire_lease();
        assert_eq!(reg.active_leases(), 1);
        reg.release_lease(g);
        assert_eq!(reg.active_leases(), 0);
    }

    #[test]
    fn lease_guard_releases_on_drop() {
        let reg = registry();
        {
            let _guard = LeaseGuard::new(reg.clone());
            assert_eq!(reg.active_leases(), 1, "句柄在作用域内须在租");
        }
        assert_eq!(reg.active_leases(), 0, "drop 即归还（finally 语义）");
    }

    #[test]
    fn inflight_lease_keeps_old_generation_after_content_change() {
        let reg = registry();
        let before = reg.lease_generation();
        // 模拟「轮中热更新」：内容变更推进代际，但在租轮次绑定的代际号不变——
        // 它持旧快照跑完，新代际只对下一轮生效（「本轮所见即本轮所用」）。
        let guard = LeaseGuard::new(reg.clone());
        assert_eq!(guard.generation(), before);
        // 热更新：注册表内容变更推进代际（生产路径同款动作）。
        reg.advance_leases();
        assert_eq!(reg.lease_generation(), before + 1);
        // 在租句柄的代际号不变；新 acquire 拿到新代际。
        assert_eq!(guard.generation(), before);
        let fresh = reg.acquire_lease();
        assert_eq!(fresh, before + 1);
        reg.release_lease(fresh);
        reg.release_lease(guard.generation());
    }
}
