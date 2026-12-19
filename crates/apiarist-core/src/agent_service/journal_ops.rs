//! 幂等日志等待与错误归一：供任务提交、任务控制与知识候选共用。

use super::error::ServiceError;
use super::idempotency::{now_ms, Begin, JournalRecord};
use super::service::AgentService;
use serde_json::Value;
use std::time::{Duration, Instant};

impl AgentService {
    pub(super) fn begin_journal(
        &self,
        key: &str,
        record: JournalRecord,
    ) -> Result<Begin, ServiceError> {
        self.journal.begin(key, record).map_err(|e| {
            if e.downcast_ref::<super::idempotency::RequestConflict>()
                .is_some()
            {
                ServiceError::conflict(e.to_string())
            } else {
                ServiceError::new("JOURNAL_ERROR", e.to_string())
            }
        })
    }

    /// 同一 requestId 已有 pending 记录时等待持有者写入 done；超时返回可重试错误。
    ///
    /// 年龄每轮按记录自身的 `updated_at_ms` 重算：持有者持续写入（例如写入 scopeId）
    /// 会把年龄刷新，只有真正卡死的记录才会超过上限。
    pub(super) async fn await_pending(
        &self,
        key: &str,
        pending: JournalRecord,
    ) -> Result<Value, ServiceError> {
        let deadline = Instant::now() + Duration::from_secs(3);
        let mut current = pending;
        loop {
            if current.is_done() {
                return current
                    .response
                    .ok_or_else(|| ServiceError::new("JOURNAL_ERROR", "幂等日志缺少响应"));
            }
            if now_ms() - current.updated_at_ms > PENDING_MAX_AGE_MS || Instant::now() >= deadline {
                return Err(busy_error());
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
            current = match self
                .journal
                .record(key)
                .map_err(|e| ServiceError::new("JOURNAL_ERROR", e.to_string()))?
            {
                Some(record) => record,
                None => return Err(busy_error()),
            };
        }
    }
}

/// pending 记录最长可等待多久；超过即认为持有者已消失。
pub(super) const PENDING_MAX_AGE_MS: i64 = 60_000;

fn busy_error() -> ServiceError {
    ServiceError::new(
        "IDEMPOTENCY_IN_PROGRESS",
        "同一 requestId 的请求仍在处理中，请稍后用相同 requestId 重试",
    )
    .retryable(true)
}
