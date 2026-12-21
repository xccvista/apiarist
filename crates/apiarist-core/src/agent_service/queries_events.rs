//! 事件查询：游标推进、窗口断档提示与体积裁剪。
//!
//! 裁剪原则：**从最早的事件开始装，cursor 只推进到真正交付的位置**。早期实现先取
//! cursor 再丢最旧事件，会让调用方按 cursor 续拉时永久跳过被丢掉的几条。
//!
//! 模型目录事件（`afterRevision` 显式开启）走独立的 revision 游标：
//! 项目事件与模型事件各自只推进到真正交付的位置，互不覆盖。

use super::error::ServiceError;
use super::events_assemble::AssembleInput;
use super::events_model::{ModelBatch, MODEL_NOTICE_PAGE};
use super::input::{deny_extra, opt_i64, opt_str, opt_u64, req_str};
use super::service::AgentService;
use serde_json::{json, Map, Value};
use std::time::{Duration, Instant};

impl AgentService {
    pub(super) async fn events(
        &mut self,
        args: &Map<String, Value>,
    ) -> Result<Value, ServiceError> {
        deny_extra(
            args,
            &[
                "projectId",
                "workflowId",
                "taskId",
                "afterSeq",
                "afterRevision",
                "limit",
                "waitSeconds",
            ],
        )?;
        let project_id = req_str(args, "projectId")?;
        let workflow_id = opt_str(args, "workflowId")?;
        let task_id = opt_str(args, "taskId")?;
        self.ensure_project(&project_id)?;
        let after = match opt_i64(args, "afterSeq")? {
            Some(v) if v < 0 => return Err(ServiceError::invalid("afterSeq 应为非负整数")),
            Some(v) => v,
            None => 0,
        };
        let after_revision = match opt_i64(args, "afterRevision")? {
            Some(v) if v < 0 => return Err(ServiceError::invalid("afterRevision 应为非负整数")),
            other => other,
        };
        if let Some(wid) = &workflow_id {
            self.ensure_workflow_visible(&project_id, wid)?;
        }
        if let Some(tid) = &task_id {
            let task = self.fetch_task(&project_id, tid).await?;
            self.ensure_workflow_visible(
                &project_id,
                task["scope_id"].as_str().unwrap_or_default(),
            )?;
        }
        // caller 隔离：不带 workflowId/taskId 的项目级查询也必须只返回本调用方提交的编排，
        // 否则「同项目其他调用方的事件」会随项目级增量读取一起泄露。
        let owned: Option<std::collections::HashSet<String>> =
            (self.config.policy.task_visibility == "caller").then(|| {
                self.journal
                    .owned_workflows(self.config.caller_id.trim(), &project_id)
                    .into_iter()
                    .collect()
            });
        let limit = opt_u64(args, "limit")?.unwrap_or(50);
        if !(1..=200).contains(&limit) {
            return Err(ServiceError::invalid("limit 取值 1–200"));
        }
        let wait = opt_u64(args, "waitSeconds")?.unwrap_or(0);
        if wait > self.config.policy.max_event_wait_seconds {
            return Err(ServiceError::invalid(format!(
                "waitSeconds 超过策略上限 {}",
                self.config.policy.max_event_wait_seconds
            )));
        }
        let visible_ids = self.config.models.visible_endpoints.clone();
        let model_limit = (limit as usize).min(MODEL_NOTICE_PAGE);
        let mut model_scan = after_revision.unwrap_or(0);
        let deadline = Instant::now() + Duration::from_secs(wait);
        loop {
            let (raw, gap) = self.fetch_events_since(&project_id, after).await?;
            let owned = owned.as_ref();
            let matched: Vec<&Value> = raw
                .iter()
                .filter(|e| e["seq"].as_i64().unwrap_or(0) > after)
                .filter(|e| {
                    workflow_id
                        .as_deref()
                        .is_none_or(|wid| e["scope_id"].as_str() == Some(wid))
                })
                .filter(|e| {
                    task_id
                        .as_deref()
                        .is_none_or(|tid| e["task_id"].as_str() == Some(tid))
                })
                .filter(|e| {
                    owned.is_none_or(|set| {
                        e["scope_id"].as_str().is_some_and(|wid| set.contains(wid))
                    })
                })
                .collect();
            let mut model_batch: Option<ModelBatch> = None;
            let mut scan_more = false;
            if after_revision.is_some() {
                let batch = self
                    .fetch_model_batch(model_scan, model_limit, &visible_ids)
                    .await?;
                if batch.events.is_empty() && batch.page_cursor > model_scan {
                    model_scan = batch.page_cursor;
                    scan_more = batch.has_more_global;
                }
                model_batch = Some(batch);
            }
            let model_ready = model_batch.as_ref().is_some_and(|b| !b.events.is_empty());
            if !matched.is_empty() || model_ready || Instant::now() >= deadline {
                return Ok(self.assemble_events(AssembleInput {
                    project_id: &project_id,
                    after,
                    gap,
                    matched: &matched,
                    limit: limit as usize,
                    max_bytes: self.config.policy.max_result_bytes,
                    after_revision,
                    batch: model_batch.as_ref(),
                }));
            }
            if scan_more {
                continue;
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                continue;
            }
            tokio::time::sleep(remaining.min(Duration::from_millis(500))).await;
        }
    }

    /// 取项目最近事件，必要时扩大窗口以覆盖 `afterSeq`。
    ///
    /// 交付窗口上限是 5000 条；探测时多要 1 条（5001）：内核实返 5000 说明历史恰好完整，
    /// 内核实返 5001 才证明窗口外确实还有更早的事件。返回 `(events, gap)`：
    /// `gap=true` 表示窗口外可能还有 `afterSeq` 之后的项目事件不在可读范围，调用方需要重新同步。
    /// 注意 `seq` 是内核全表自增键，同项目内序号必然有空隙，不能拿「首条 > after+1」
    /// 推断事件丢失；`first <= after + 1` 时则可以确定没有漏掉 `afterSeq` 之后的事件。
    async fn fetch_events_since(
        &mut self,
        project_id: &str,
        after: i64,
    ) -> Result<(Vec<Value>, bool), ServiceError> {
        let mut fetch: i64 = 500;
        loop {
            let res = self
                .rpc(
                    "orchestration/event/list",
                    json!({ "projectId": project_id, "limit": fetch }),
                )
                .await?;
            let events: Vec<Value> = res["events"].as_array().cloned().unwrap_or_default();
            let first = events.first().and_then(|e| e["seq"].as_i64());
            let (covered, gap) = window_verdict(fetch, events.len(), first, after);
            if covered {
                return Ok((events, gap));
            }
            fetch = (fetch * 2).min(EVENT_FETCH_PROBE);
        }
    }
}

const EVENT_FETCH_PROBE: i64 = 5_001;

/// 窗口判定：`fetch` 是请求的上限，`returned` 是内核**实际**返回条数。
///
/// - 返满请求且尚未到探测上限：窗口被填满，继续扩大；
/// - 探测请求 5001 实际只返 <=5000：完整历史已在窗口内，不算截断；
/// - 探测请求 5001 返满 5001 且最早可见事件仍晚于 `afterSeq + 1`：窗口外可能还有
///   `afterSeq` 之后的事件，需要重新同步（保守信号：seq 空隙也可能造成首条跳跃）；
/// - `first <= after + 1`：已覆盖游标之后的第一条可能的项目事件，无需重同步。
pub(super) fn window_verdict(
    fetch: i64,
    returned: usize,
    first_seq: Option<i64>,
    after: i64,
) -> (bool, bool) {
    let truncated = returned as i64 >= fetch;
    let reached_probe = fetch >= EVENT_FETCH_PROBE && truncated;
    let covers_cursor = first_seq.is_some_and(|f| f <= after.saturating_add(1));
    let covered = !truncated || covers_cursor || reached_probe;
    let gap = reached_probe && first_seq.is_some_and(|f| f > after.saturating_add(1));
    (covered, gap)
}
