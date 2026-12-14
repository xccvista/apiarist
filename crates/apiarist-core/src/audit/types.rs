//! 审计：事件与校验报告。

use crate::permission::Approval;

use serde::Serialize;

use serde_json::Value;

/// 链校验结果；`broken_at` 是导出数组里的 0 基下标。
#[derive(Debug, Clone, Serialize)]
pub struct ChainVerifyReport {
    pub ok: bool,
    pub checked: usize,
    pub broken_at: Option<usize>,
    pub reason: Option<String>,
    /// 最后一条的 `chain_hash`；无事件时等于 genesis。
    pub head: String,
}

/// 一条审计事件；`approval` 为 None 表示该动作不经过授权门控。
#[derive(Debug, Clone)]
pub struct AuditEvent {
    pub id: String,
    pub at: i64,
    pub session_id: Option<String>,
    pub action: String,
    pub path: Option<String>,
    pub approval: Option<Approval>,
    pub hash_before: Option<String>,
    pub hash_after: Option<String>,
    pub detail: Option<Value>,
}

impl AuditEvent {
    pub fn new(session_id: Option<String>, action: impl Into<String>) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            at: chrono::Utc::now().timestamp_millis(),
            session_id,
            action: action.into(),
            path: None,
            approval: None,
            hash_before: None,
            hash_after: None,
            detail: None,
        }
    }
}
