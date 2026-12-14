//! 审批：判定结果。

use serde::Serialize;

use serde_json::Value;

/// 单个条目的裁定结果；批量裁定时逐项回显。
#[derive(Debug, Clone, Serialize)]
pub struct DecisionOutcome {
    pub item_id: String,
    /// 本次是否真正迁移了状态（已非 pending 时为 false）。
    pub ok: bool,
    /// 裁定后的条目状态；前置校验失败时仍是 `pending`。
    pub state: String,
    /// 批准后的副作用结果；未执行时为 `null`。
    pub effect: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
