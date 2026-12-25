//! 编排调度器：worker 执行派发（任务级核对在 `task_verify.rs`）。

use crate::logging::LogErr;

use crate::state::{ScopeRow, TaskEventInput, TaskRow};
use crate::sync_ext::MutexExt;
use crate::worker::ExecCtx;
use serde_json::json;
use std::sync::Arc;

use super::consts::DEFAULT_LEASE_MS;
use super::isolation;
use super::outbox::spawn_lease_keeper;
use super::types::Orchestrator;
use super::workspace_dir;

impl Orchestrator {
    /// 派发一次 worker 执行：租约由心跳续期，进度预算在模型调用期间挂起。
    pub(super) fn dispatch_execution(self: &Arc<Self>, task: TaskRow, scope: ScopeRow) {
        let Some(worker) = self.worker.clone() else {
            return;
        };
        // 按任务 kind 判断可执行性：command 子任务不依赖模型配置（can_execute 内部路由）。
        if !worker.can_execute(&task) {
            return;
        }
        {
            let mut set = self.executing.lock_recover();
            if !set.insert(task.id.clone()) {
                return;
            }
        }
        let _ = self.store.suspend_task_budget(&task.id);
        let engine = self.clone();
        tokio::spawn(async move {
            // 启动前硬校验：tick 传入的可能是过期快照（任务已被别的线程收尾/推进）。
            // 只有 DB 当前行仍是 running 且 epoch 一致才继续，否则摘占位直接放弃，
            // 严禁建 worktree、建 session 或调用 worker.execute。
            match engine.store.get_task(&task.id) {
                Ok(Some(cur)) if cur.status == "running" && cur.epoch == task.epoch => {}
                Ok(Some(cur)) => {
                    engine.executing.lock_recover().remove(&task.id);
                    log::info!(
                        "放弃重复派发：任务 {} 当前状态 {}（epoch {}），与快照（epoch {}）不符",
                        task.id,
                        cur.status,
                        cur.epoch,
                        task.epoch
                    );
                    return;
                }
                Ok(None) => {
                    engine.executing.lock_recover().remove(&task.id);
                    log::info!("放弃重复派发：任务 {} 已不在数据库中", task.id);
                    return;
                }
                Err(e) => {
                    engine.executing.lock_recover().remove(&task.id);
                    log::warn!("放弃重复派发：查询任务 {} 状态失败：{e}", task.id);
                    return;
                }
            }
            // 租约先续上：worktree 准备要跑 git（单条上限 30s，见 worktree::git_exec），
            // 晚于建会话会让租约在准备期间先到期。
            let heartbeat = spawn_lease_keeper(
                engine.store.clone(),
                task.id.clone(),
                task.epoch,
                &["running"],
                DEFAULT_LEASE_MS,
            );
            // 准备阶段失败的统一收尾：停心跳、按执行失败落终态、再摘 executing。
            // 顺序关键：先落库推进状态再释放内存占位，避免收尾窗口内 tick 用旧
            // running 快照重复派发（实测曾因此双起 worker）。
            let fail_prep = |msg: String| {
                heartbeat.abort();
                engine.fail_execution(&task, msg);
                engine.executing.lock_recover().remove(&task.id);
            };
            // v27 worktree 隔离：建不出工作区就按执行失败处理，不静默回落到交付目录
            // （回落会让「根本没改到代码」看起来像成功）。
            let worktree = match isolation::prepare(&engine.store, &scope, &task).await {
                Ok(p) => p,
                Err(e) => {
                    fail_prep(format!("worktree 隔离准备失败：{e}"));
                    return;
                }
            };
            // isolation=none 的 llm 子任务：交付目录用结构化命名
            // （workspaces/<projectId>/<时间>-t<编号>-<slug>/），主会话按时间序追溯每轮产物；
            // 分配失败同样按执行失败处理，不回落 uuid 目录。
            let delivery = if worktree.is_none() && task.kind != "command" {
                match workspace_dir::allocate(
                    &engine.store,
                    &task.project_id,
                    &task.id,
                    &task.title,
                ) {
                    Ok(p) => Some(p),
                    Err(e) => {
                        fail_prep(format!("交付目录分配失败：{e}"));
                        return;
                    }
                }
            } else {
                None
            };
            // worker 子会话只为 llm 子任务建（command 子任务不产生模型上下文）。
            // parent_session_id 保留给「创建编排的会话」——父会话进度通知写回它
            // （orchestrator::notify）；worker 子会话 id 记入 task.claimed 事件
            // payload 作追溯凭据（FR-ORCH-25），不再覆写 parent_session_id。
            // 隔离开启时把任务工作区绑成会话工作目录：worker 的写边界随之收敛到这棵子树。
            let worker_session = if task.kind == "command" {
                None
            } else {
                // worktree 与交付目录二选一：隔离任务绑工作区，否则绑结构化交付目录。
                let wd = worktree
                    .as_ref()
                    .or(delivery.as_ref())
                    .map(|p| p.to_string_lossy().into_owned());
                match engine.store.create_session(
                    &format!("worker: {}", task.title),
                    None,
                    task.model.as_deref(),
                    wd.as_deref(),
                    Some(&task.project_id),
                    "worker",
                ) {
                    Ok(s) => Some(s),
                    Err(_) => {
                        // 建会话失败走单次补全降级（历史行为不变），但刚建的交付目录
                        // 已无消费者，删掉空目录避免留孤儿。
                        if let Some(d) = delivery.as_ref() {
                            std::fs::remove_dir(d).ignore_with_log("清理未使用的交付目录");
                        }
                        None
                    }
                }
            };
            let result = worker
                .execute(
                    &task,
                    &scope,
                    ExecCtx {
                        worker_session: worker_session.as_ref(),
                        upstream: &crate::worker::collect_upstream_context(&engine.store, &task),
                        work_dir: worktree.as_deref(),
                    },
                )
                .await;
            heartbeat.abort();
            if let Some(s) = &worker_session {
                let _ = engine.store.close_session(&s.id);
            }
            // 收尾：把工作区改动提交回任务分支。只提交，合并回主线仍须人工批准。
            if let Some(dir) = worktree.as_deref() {
                isolation::finalize(&engine.store, &task, dir).await;
            }
            // 同样先落库（settle_execution 内部把 status 从 running 推进到终态）
            // 再摘 executing 占位，杜绝收尾窗口内的重复派发。
            engine.settle_execution(
                &task,
                &result,
                worker_session.as_ref().map(|s| s.id.clone()),
            );
            engine.executing.lock_recover().remove(&task.id);
        });
    }

    /// worker 执行失败的统一收尾：判 failed 并落终态事件。
    ///
    /// 抽出来的理由：隔离准备失败与 worker 执行失败走同一条终态路径，内联两遍会让
    /// 「失败一定收敛到 failed」这件事出现两个版本。
    pub(super) fn fail_execution(&self, task: &TaskRow, error: String) {
        if let Ok(true) = self.store.finish_task(&task.id, "failed", Some("failed")) {
            self.emit(TaskEventInput {
                project_id: &task.project_id,
                scope_id: Some(&task.scope_id),
                task_id: Some(&task.id),
                kind: "task.failed",
                category: "terminal",
                message: &format!("worker 执行失败：{error}"),
                payload: Some(&json!({ "harness": "worker", "error": error })),
                dedupe_key: Some(&format!("worker-failed-{}-{}", task.id, task.epoch)),
            })
            .ignore_with_log("编排事件补记");
        }
    }
}
