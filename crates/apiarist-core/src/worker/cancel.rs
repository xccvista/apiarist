//! worker 取消通道（v26）：让 `orch_cancel` / scope 停止能打断执行中的 worker。
//!
//! 背景：此前 worker 工具循环的 cancel_rx 是空 watch 通道，任务取消只改库状态，
//! 执行中的循环要跑满 600s 总预算才结束，完成时以 `task.late_artifact` 丢弃——
//! 预算照烧、结果全丢。这里用与 `endpoint::RunHandle` 同构的注册表把取消置位
//! 接进 worker 循环。
//!
//! 注册键是 **worker 子会话 id**：worker 循环手里只有会话，而工具面
//! （`orch_cancel`）只有 task id——反查走 `tasks.claim` 的落库链：
//! 派发面在提交声明前已把 worker 会话 id 记进 `task.claimed` 事件 payload，
//! 但那在任务执行期还不可得。因此改为**双键登记**：`register` 同时登记
//! task id 与会话 id 两个键指向同一发送端，取消任一键都命中。

use crate::sync_ext::MutexExt;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use tokio::sync::watch;

/// 进程内「执行中 worker 任务」取消句柄注册表（键 → cancel 发送端）。
/// 键同时含 task id 与 worker 会话 id（同一发送端登记两次）。
/// 进程单例（与 `tools::web::cache` 同一 OnceLock 口径）：worker 与 orch_cancel
/// 工具分属不同调用链，没有共同的对象可以挂，进程级注册表是最小接线。
static TASK_RUNS: OnceLock<Mutex<HashMap<String, watch::Sender<bool>>>> = OnceLock::new();

/// task id → worker 子会话 id 的映射（C3：关缝要会话键，取消句柄是 task 键）。
/// 与 TASK_RUNS 同一把锁口径，登记/注销同步维护。
static TASK_SESSIONS: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

/// 派发面登记：执行开始前注册，结束时必须 [`unregister`]。
/// `task_id` 与 `session_id` 双键指向同一发送端；返回接收端，
/// worker 循环把它传进工具执行与流式收集。
pub(crate) fn register(task_id: &str, session_id: &str) -> watch::Receiver<bool> {
    let (tx, rx) = watch::channel(false);
    let mut runs = registry();
    // 同一任务重试（epoch 递增）时旧句柄可能残留：覆盖即可，旧接收端随循环退出被 drop。
    runs.insert(task_id.to_string(), tx.clone());
    runs.insert(session_id.to_string(), tx);
    sessions_registry().insert(task_id.to_string(), session_id.to_string());
    rx
}

/// 任务收尾注销（两个键都清）。重复调用无副作用。
pub(crate) fn unregister(task_id: &str, session_id: &str) {
    let mut runs = registry();
    runs.remove(task_id);
    runs.remove(session_id);
    sessions_registry().remove(task_id);
}

/// 按 task id 取消一个执行中的 worker 任务。
/// 返回是否命中（false = 无执行中循环 / 已收尾）。
pub(crate) fn cancel_by_task(task_id: &str) -> bool {
    registry()
        .get(task_id)
        .map(|tx| tx.send(true).is_ok())
        .unwrap_or(false)
}

/// 按 task id 取消并关闭审批投递缝（C3 轮次围栏）。
///
/// 注册表是双键（task id / worker 子会话 id）指向同一发送端：先取 task 键
/// 对应的会话键（`session_of_task`），再关缝——关缝必须用**会话 id**
/// （审批 pending 按会话登记）。worker 现状是 audit_only 路径
/// （`tools/auth.rs`），本就不会产生 pending 审批；本函数把缝显式关上，
/// 防止未来 worker 引入交互审批后出现「取消后迟到裁定投进已关闭轮次」的裂缝。
pub(crate) fn cancel_task_with_fence(task_id: &str, broker: &crate::permission::Broker) -> bool {
    let session_id = session_of_task(task_id);
    let hit = cancel_by_task(task_id);
    if let Some(sid) = session_id {
        broker.close_session_turn(&sid);
    }
    hit
}

/// 经注册表反查 task 对应的 worker 子会话 id（C3 关缝用）。
fn session_of_task(task_id: &str) -> Option<String> {
    sessions_registry().get(task_id).cloned()
}

/// 取 task→session 映射（已加锁，与 TASK_RUNS 同一 lock_recover 口径）。
fn sessions_registry() -> std::sync::MutexGuard<'static, HashMap<String, String>> {
    TASK_SESSIONS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock_recover()
}

/// 取注册表锁。毒化恢复一律走 `sync_ext::MutexExt::lock_recover`
/// （锁毒化策略只写在 sync_ext，AGENTS.md §3）：静态表内只有 watch 发送端
/// （本身不会 panic），持锁面极小（map 读写），恢复安全。
fn registry() -> std::sync::MutexGuard<'static, HashMap<String, watch::Sender<bool>>> {
    TASK_RUNS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock_recover()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancel_by_task_hits_registered_session() {
        let rx = register("task-x", "sess-x");
        assert!(cancel_by_task("task-x"), "task 键应命中");
        assert!(*rx.borrow());
        // 会话键同发送端：经 unregister 全部清理后不再命中。
        unregister("task-x", "sess-x");
        assert!(!cancel_by_task("task-x"));
        assert!(!cancel_by_task("sess-x"));
    }

    #[test]
    fn cancel_unknown_task_is_false_not_panic() {
        assert!(!cancel_by_task("never-registered"));
    }

    #[test]
    fn cancel_with_fence_closes_session_turn_via_registry() {
        // C3：取消 worker 任务时，注册表反查会话键并关缝。
        let broker = crate::permission::Broker::new();
        let rx = register("task-f", "sess-f");
        // 先造一条该会话的 pending 审批，验证关缝生效。
        let (tx, _rx2) = tokio::sync::oneshot::channel();
        let turn = crate::permission::TurnHandle::begin("sess-f", &broker);
        broker.pending.lock_recover().insert(
            "req-f".to_string(),
            crate::permission::Pending {
                tx,
                grant: None,
                turn,
            },
        );
        assert!(cancel_task_with_fence("task-f", &broker));
        assert!(*rx.borrow(), "取消句柄应置位");
        // 关缝后该会话的 pending 裁定应被拒（投递缝已关闭）。
        let res = broker.reply("req-f", crate::permission::Decision::Deny);
        assert!(res.is_err(), "关缝后裁定必须被拒：{:?}", res.err());
        assert!(
            res.unwrap_err().to_string().contains("投递缝已关闭"),
            "拒绝文案要说明缝已关闭"
        );
        unregister("task-f", "sess-f");
    }

    #[test]
    fn session_of_task_finds_sibling_key() {
        register("task-s", "sess-s");
        assert_eq!(session_of_task("task-s").as_deref(), Some("sess-s"));
        unregister("task-s", "sess-s");
        assert!(session_of_task("nope").is_none());
    }
}
