//! worker：执行路由后端——按任务声明的 `kind` 分派到命令执行或 LLM 补全。
//!
//! `verify` / `verify_window` 在具备核对模型时走 LLM；进入 `verify` 前由编排器先做
//! 机器硬判据（非零退出/超时/`claim.status=failed` 直接判败），无核对模型时 `llm` 挂起、
//! `command` 退出码为 0 走确定性裁定（ADR 0041 D1/D2，见 `orchestrator::task_verify`）。

use super::{
    CommandRunner, ExecCtx, LlmWorker, VerifyOutcome, WindowBatch, WindowOutcome, WorkOutcome,
    WorkerBackend,
};
use crate::agent::AgentRuntime;
use crate::state::{ScopeRow, TaskRow};
use anyhow::Result;
use futures_util::future::BoxFuture;
use std::sync::Arc;

pub struct RoutingWorker {
    llm: LlmWorker,
    command: CommandRunner,
}

impl RoutingWorker {
    /// `rt` 是主会话与 worker 共用的执行依赖（见 [`AgentRuntime`]）；
    /// 命令子任务只需要状态库，从同一个 runtime 上取。
    pub fn new(rt: Arc<AgentRuntime>) -> Self {
        Self {
            llm: LlmWorker::new(rt.clone()),
            command: CommandRunner::new(rt.store.clone()),
        }
    }
}

impl WorkerBackend for RoutingWorker {
    fn available(&self) -> bool {
        self.llm.available()
    }

    fn can_execute(&self, task: &TaskRow) -> bool {
        // command 子任务不依赖模型配置；llm 子任务跟随 LLM 可用性。
        task.kind == "command" || self.llm.available()
    }

    fn can_verify(&self, task: &TaskRow) -> bool {
        self.llm.can_verify(task)
    }

    fn execute<'a>(
        &'a self,
        task: &'a TaskRow,
        scope: &'a ScopeRow,
        ctx: ExecCtx<'a>,
    ) -> BoxFuture<'a, Result<WorkOutcome>> {
        Box::pin(async move {
            if task.kind == "command" {
                // command 子任务无会话上下文，但 v27 worktree 隔离对它同样生效：
                // 命令跑在任务专属工作区里，不再与同 scope 的其他任务共写项目根。
                let result = self.command.run(task, ctx.work_dir).await?;
                return Ok(WorkOutcome { result });
            }
            self.llm.execute(task, scope, ctx).await
        })
    }

    fn verify<'a>(
        &'a self,
        task: &'a TaskRow,
        scope: &'a ScopeRow,
    ) -> BoxFuture<'a, Result<VerifyOutcome>> {
        self.llm.verify(task, scope)
    }

    fn verify_window<'a>(&'a self, batch: &'a WindowBatch) -> BoxFuture<'a, Result<WindowOutcome>> {
        self.llm.verify_window(batch)
    }
}
