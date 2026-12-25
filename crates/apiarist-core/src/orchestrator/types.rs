//! 编排调度器：类型定义。

use crate::state::Store;
use crate::worker::WorkerBackend;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;
use std::sync::atomic::AtomicI64;
use std::sync::{Arc, Mutex};

pub struct Orchestrator {
    pub(super) store: Arc<Store>,
    /// 进程内通知总线（WS 连接订阅后转发 `orchestration/event`）。
    pub(super) out: tokio::sync::broadcast::Sender<String>,
    pub(super) running: AtomicBool,
    /// 合并窗口：已观察到的最大事件序号 + 窗口内事件计数 + 窗口截止 + 窗口起始序号。
    pub(super) watch: Mutex<(i64, i64, i64, i64)>,
    /// 进程内 worker；None = 只做确定性调度与核对（测试 / 离线）。
    pub(super) worker: Option<Arc<dyn WorkerBackend>>,
    /// 正在执行 / 正在核对的 taskId，避免重复派发。
    pub(super) executing: Mutex<HashSet<String>>,
    pub(super) verifying: Mutex<HashSet<String>>,
    /// 核对重试账本（键 `{taskId}:{epoch}`，内存态：重启清零重给一轮机会，见 ADR 0041 D3）。
    pub(super) verify_ledger: Mutex<HashMap<String, super::verify_policy::VerifyRetry>>,
    /// 正在进行合并窗口语义核对的项目，避免同一窗口重复调用模型。
    pub(super) window_verifying: Mutex<HashSet<String>>,
    /// 进程启动以来窗口语义核对的模型调用次数（界面状态条展示）。
    pub(super) window_model_calls: AtomicI64,
    /// 进程启动以来合并窗口节省的模型调用次数（口径见 verification.rs）：
    /// 窗口批量核对把「逐事件一次调用」压成一次，确定性降级连这一次都省了。
    pub(super) window_saved_inference: AtomicI64,
    /// 父会话进度通知的事件游标：只处理此 seq 之后的新终态事件（首跑建立基线，不回补历史）。
    pub(super) notify_cursor: AtomicI64,
    /// outbox 投递游标（C5 水位补投）：只投游标之后的新事件；
    /// 首跑以建库时最大 outbox id 为基线，历史不重放（重连补投走 event/list）。
    pub(super) delivered_cursor: AtomicI64,
}
