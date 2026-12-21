//! 需求生命周期与验收决定（ADR 0037 / O23 第一批）。
//!
//! 独立需求聚合：需求、修订、轮次、决定与 Spec 条目桥接。
//! 交付检查 / 豁免 / 脚本授权 / Hook 属后续卡；本模块不改 `spec_requirements` 语义。

mod bridge;
mod catalog;
mod lifecycle;
mod rows;
mod rpc;
#[cfg(test)]
mod tests;

pub use bridge::{add_from_spec, SpecBridgeOutcome};
pub use catalog::{create, get, list, RequirementDetail};
pub use lifecycle::{decide, revise, DecideInput, ReviseInput};
pub use rpc::call;

use anyhow::{bail, Result};
use serde::Serialize;
use serde_json::Value;

/// 需求对象（项目内稳定编号 `REQ-NNN`）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Requirement {
    pub id: String,
    pub project_id: String,
    pub code: String,
    pub title: String,
    pub status: String,
    pub current_revision: i64,
    pub current_round: i64,
    pub upstream_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 需求修订（`goal` / `acceptance` 快照）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequirementRevision {
    pub requirement_id: String,
    pub revision: i64,
    pub goal: String,
    pub acceptance: String,
    pub created_at: i64,
}

/// 交付轮次（按需求全局递增，记录该轮绑定的修订）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequirementRound {
    pub requirement_id: String,
    pub round: i64,
    pub revision: i64,
    pub status: String,
    pub submitted_at: Option<i64>,
    pub decided_at: Option<i64>,
}

/// 结构化决定（append-only）。
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequirementDecision {
    pub id: String,
    pub requirement_id: String,
    pub revision: i64,
    pub round: i64,
    pub decision: String,
    pub actor: String,
    pub actor_source: String,
    pub channel: String,
    pub expected_revision: i64,
    pub expected_round: i64,
    pub payload: Option<Value>,
    pub created_at: i64,
}

pub(super) const STATUSES: [&str; 5] = [
    "initiated",
    "in_progress",
    "pending_acceptance",
    "closed",
    "archived",
];

pub(super) const CHANNELS: [&str; 3] = ["chat_card", "inbox", "industry"];

pub(super) const DECISIONS: [&str; 6] = [
    "confirm",
    "submit",
    "accept",
    "return",
    "terminate",
    "archive",
];

pub(super) fn status_zh(status: &str) -> &'static str {
    match status {
        "initiated" => "已发起",
        "in_progress" => "进行中",
        "pending_acceptance" => "待验收",
        "closed" => "已终结",
        "archived" => "已归档",
        _ => "未知状态",
    }
}

pub(super) fn validate_channel(channel: &str) -> Result<()> {
    if CHANNELS.contains(&channel) {
        Ok(())
    } else {
        bail!("未知决定通道: {channel}（仅支持 chat_card / inbox / industry）")
    }
}

pub(super) fn validate_decision(decision: &str) -> Result<()> {
    if DECISIONS.contains(&decision) {
        Ok(())
    } else if decision == "revise" {
        bail!("修订请使用 chain/requirement/revise")
    } else {
        bail!("未知决定: {decision}")
    }
}
