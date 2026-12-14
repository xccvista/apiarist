//! worker：执行路由后端——按任务声明的 `kind` 分派到命令执行或 LLM 补全。
//!
//! `verify` / `verify_window` 始终走 LLM：命令子任务的语义核对同样要看模型结论；
//! 没有可用端点时由调度器退回确定性 harness（见 `orchestrator::tick`）。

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
