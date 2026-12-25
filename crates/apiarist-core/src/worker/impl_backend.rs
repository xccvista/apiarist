//! worker：LLM 后端实现。

use crate::state::{ScopeRow, TaskRow};

use anyhow::Result;

use futures_util::future::BoxFuture;

use serde_json::json;

use super::*;

impl WorkerBackend for LlmWorker {
    fn available(&self) -> bool {
        self.rt
            .models
            .list()
            .map(|list| list.iter().any(|e| e.is_default))
            .unwrap_or(false)
    }

    fn can_verify(&self, task: &TaskRow) -> bool {
        self.resolve_for_verify(task).is_ok()
    }

    fn execute<'a>(
        &'a self,
        task: &'a TaskRow,
        scope: &'a ScopeRow,
        ctx: ExecCtx<'a>,
    ) -> BoxFuture<'a, Result<WorkOutcome>> {
        Box::pin(async move {
            let (ep, model) = self.resolve_for(task)?;
            // D5：角色绑定命中时把角色 prompt 拼进首条系统消息。
            let role_prompt = self.role_prompt_for(task);
            // D2（决策 1）：有 worker 子会话走工具循环（免审批 + 全量审计）；
            // 建会话失败（ctx 无会话）降级为旧的单次补全路径。
            let done = match ctx.worker_session {
                Some(sess) => super::loop_chat::run(self, task, scope, sess, &ep, &model).await?,
                None => {
                    anyhow::ensure!(
                        !crate::knowledge::delivery::scope::protected(
                            &self.rt.store,
                            &task.scope_id
                        )?,
                        "受管编排需要独立执行会话"
                    );
                    // 单次补全降级路径（v26）：没有隔离工作目录的写边界语义，
                    // 环境段只带上游结果，项目根与交付目录不注入。
                    // 账本注入与工具循环路径保持一致（D2）。
                    let ledger = super::ledger::collect_ledger(&self.rt.store, &task.scope_id);
                    let fallback = super::ExecContext {
                        project_root: None,
                        work_dir: None,
                        upstream: ctx.upstream,
                        ledger: &ledger,
                    };
                    complete(
                        &self.rt.models,
                        &ep,
                        &model,
                        build_exec_messages(task, scope, role_prompt.as_deref(), &fallback),
                        CompleteOptions::for_call(32768, Some(0.2)),
                        None,
                    )
                    .await?
                }
            };
            let (claim_text, body) = split_claim(&done.text);
            // 要点摘要进 claim/evidence，交付全文在 artifacts 另存（大输出不整体进库）。
            let mut artifacts = vec![json!({
                "kind": "model_output",
                "model": done.model,
                "endpoint": done.endpoint,
                "text": body,
            })];
            // 客观落盘证据：核对器据此判断文件是否真的写了，避免被正文自述骗过。
            if !done.files.is_empty() {
                artifacts.push(json!({
                    "kind": "delivered_files",
                    "files": done.files,
                }));
            }
            let result = TaskResult {
                kind: "model".into(),
                status: "succeeded".into(),
                summary: claim_text,
                data: json!({
                    "model": done.model,
                    "endpoint": done.endpoint,
                    "usage": done.usage,
                }),
                artifacts,
            };
            Ok(WorkOutcome { result })
        })
    }

    fn verify<'a>(
        &'a self,
        task: &'a TaskRow,
        scope: &'a ScopeRow,
    ) -> BoxFuture<'a, Result<VerifyOutcome>> {
        Box::pin(async move {
            let route = self.resolve_for_verify(task)?;
            let messages = build_verify_messages(task, scope);
            // 思考模型（Qwen3.8-27b 最高思考档）推理段可达数千 tokens，
            // 420 会把 verdict JSON 截断（2026-12-08 试点实测），按 32K 给足。
            let review = crate::knowledge::delivery::scope::Review {
                store: &self.rt.store,
                task,
                endpoint: &route.endpoint,
            };
            let check =
                if crate::knowledge::delivery::scope::protected(&self.rt.store, &task.scope_id)? {
                    Some(&review as &dyn crate::provider::RequestCheck)
                } else {
                    None
                };
            // ADR 0041 D6：核对温度 0（只降采样方差），无外层整轮硬超时。
            let done = complete(
                &self.rt.models,
                &route.endpoint,
                &route.model,
                messages,
                CompleteOptions::for_call(32768, Some(0.0)),
                check,
            )
            .await?;
            let (verdict, reason) = parse_verdict(&done.text)?;
            Ok(VerifyOutcome {
                verdict,
                reason,
                model: done.model,
                independent: route.independent,
                review_fallback_reason: route.review_fallback_reason,
            })
        })
    }

    fn verify_window<'a>(&'a self, batch: &'a WindowBatch) -> BoxFuture<'a, Result<WindowOutcome>> {
        Box::pin(async move {
            let (ep, default_model) = self.resolve_default()?;
            let messages = build_window_messages(batch);
            // 同任务核对同样按 2026-12-09 裁定给足 32K（单轮输出甜点、含思考链；
            // 预算过小会把推理段截断、摘要降级为确定性记录——试点已实测）。
            let done = complete(
                &self.rt.models,
                &ep,
                &default_model,
                messages,
                CompleteOptions::for_call(32768, Some(0.2)),
                None,
            )
            .await?;
            // 窗口核对是建议性的：解析失败也返回原文摘要，不升级为调度失败。
            let summary = parse_window_summary(&done.text);
            Ok(WindowOutcome {
                summary,
                model: done.model,
            })
        })
    }
}
