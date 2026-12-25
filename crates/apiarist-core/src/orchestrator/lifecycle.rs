//! 编排调度器：构造、状态查询、启动与重启恢复。

use crate::logging::LogErr;

use crate::state::{Store, TaskEventInput};
use crate::sync_ext::MutexExt;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use super::consts::TICK_MS;
use super::types::Orchestrator;
use crate::worker::WorkerBackend;

impl Orchestrator {
    pub fn new(store: Arc<Store>) -> Arc<Self> {
        Self::build(store, None)
    }

    /// 注入执行后端（`apiarist serve` 使用）：按任务 kind 路由到命令执行或 LLM 补全。
    ///
    /// 入参是 [`crate::agent::AgentRuntime`]——主会话与 worker 共用的执行依赖，
    /// 不再逐个传 store / models / broker / mcp：那四个东西的组合就是 runtime 本身。
    pub fn with_workers(store: Arc<Store>, rt: Arc<crate::agent::AgentRuntime>) -> Arc<Self> {
        let worker = Arc::new(crate::worker::RoutingWorker::new(rt));
        Self::build(store, Some(worker))
    }

    /// 测试注入：自定义 worker 后端。
    pub fn with_backend(store: Arc<Store>, worker: Arc<dyn WorkerBackend>) -> Arc<Self> {
        Self::build(store, Some(worker))
    }

    fn build(store: Arc<Store>, worker: Option<Arc<dyn WorkerBackend>>) -> Arc<Self> {
        let (out, _) = tokio::sync::broadcast::channel(512);
        // C5 水位补投基线：建库时最大 outbox created_at 之前的历史不重放
        //（重连补投走 event/list，与父会话通知首跑基线同口径）。
        let baseline = store.max_outbox_created_at().unwrap_or(0);
        Arc::new(Self {
            store,
            out,
            running: AtomicBool::new(false),
            watch: Mutex::new((0, 0, 0, 0)),
            worker,
            executing: Mutex::new(HashSet::new()),
            verifying: Mutex::new(HashSet::new()),
            verify_ledger: Mutex::new(std::collections::HashMap::new()),
            window_verifying: Mutex::new(HashSet::new()),
            window_model_calls: AtomicI64::new(0),
            window_saved_inference: AtomicI64::new(0),
            // -1 = 未建基线；首次 drain 用当前最大 seq 填充，避免回补历史终态事件。
            notify_cursor: AtomicI64::new(-1),
            delivered_cursor: AtomicI64::new(baseline),
        })
    }

    /// 调度状态（界面状态条）：`sleep` → `coalescing`（窗口累积）→ `verifying`（单次核对）。
    pub fn scheduler_state(&self) -> &'static str {
        if !self.window_verifying.lock_recover().is_empty() {
            return "verifying";
        }
        let w = self.watch.lock_recover();
        if w.1 > 0 {
            "coalescing"
        } else {
            "sleep"
        }
    }

    /// 进程启动以来合并窗口语义核对的模型调用次数。
    pub fn model_calls(&self) -> i64 {
        self.window_model_calls.load(Ordering::SeqCst)
    }

    /// 进程启动以来合并窗口**节省**的模型调用次数（界面状态条展示）。
    pub fn saved_inference(&self) -> i64 {
        self.window_saved_inference.load(Ordering::SeqCst)
    }

    /// 订阅编排事件（WS 连接使用；无订阅者时事件仍以 outbox 落库，界面可回查）。
    pub fn subscribe(&self) -> tokio::sync::broadcast::Receiver<String> {
        self.out.subscribe()
    }

    /// 启动调度循环（幂等）。`shutdown` 置位后退场，不再写库。
    pub fn spawn(self: &Arc<Self>, mut shutdown: tokio::sync::watch::Receiver<bool>) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let engine = self.clone();
        tokio::spawn(async move {
            engine.recover_on_start();
            let mut ticker = tokio::time::interval(Duration::from_millis(TICK_MS as u64));
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tokio::select! {
                    _ = shutdown.changed() => break,
                    _ = ticker.tick() => {
                        if let Err(e) = engine.tick() {
                            // 事件写入失败必须显式告警，不得静默丢弃（15 §6 / 混沌验收）。
                            eprintln!("编排调度出错: {e}");
                        }
                    }
                }
            }
            engine.running.store(false, Ordering::SeqCst);
        });
    }

    /// 重启恢复：授权只在内存，`awaiting` 任务转 failed；`verifying` 重新走 harness；
    /// `running` 保留，靠租约自然到期进入阶梯（不依赖模型记忆）。
    /// `awaiting_input` **原样保留**（D7 / A1）：human 等待跨重启存活，不写
    /// dedupe 判否；超时放行由 tick 的 scan_human_timeouts 按 updated_at 锚点续管。
    /// `pub(super)`：重启恢复测试（tests/human_flow.rs）直接调用。
    pub(super) fn recover_on_start(self: &Arc<Self>) {
        let projects = match self.store.list_projects() {
            Ok(p) => p,
            Err(e) => {
                eprintln!("编排恢复读取项目失败: {e}");
                return;
            }
        };
        for p in projects {
            let tasks = match self.store.list_tasks(&p.id, None) {
                Ok(t) => t,
                Err(e) => {
                    eprintln!("编排恢复读取任务失败: {e}");
                    continue;
                }
            };
            for t in tasks {
                // verifying 交给 tick：机器硬判据优先；有核对模型走限次退避核对，无模型 llm 挂起、command 确定性裁定。
                if t.status == "awaiting" {
                    if let Ok(true) = self.store.finish_task(&t.id, "failed", Some("failed")) {
                        self.emit(TaskEventInput {
                            project_id: &t.project_id,
                            scope_id: Some(&t.scope_id),
                            task_id: Some(&t.id),
                            kind: "task.failed",
                            category: "terminal",
                            message: "内核重启：授权上下文丢失，任务失败（产物保留）",
                            payload: None,
                            dedupe_key: Some(&format!("restart-awaiting-{}", t.id)),
                        })
                        .ignore_with_log("编排事件补记");
                    }
                }
            }
        }
        let last = self.store.max_task_event_seq().unwrap_or(0);
        self.watch.lock_recover().0 = last;
    }
}
