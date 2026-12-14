//! 交付链：链路视图类型。

use crate::state::{SpecRequirementRow, SpecRevisionRow, SpecRow};

use serde::Serialize;

/// 链路中的一个可跳转对象。
#[derive(Debug, Clone, Serialize)]
pub struct ChainItem {
    pub requirement_id: String,
    pub requirement_key: String,
    pub kind: String,
    pub ref_id: String,
    pub label: String,
    pub status: String,
}

/// 一段投影：`status = done | warn | empty`。
#[derive(Debug, Clone, Serialize)]
pub struct ChainSegment {
    pub id: String,
    pub name: String,
    pub status: String,
    pub summary: String,
    pub items: Vec<ChainItem>,
}

/// 一个 Spec 的完整链路投影（只含当前最新修订）。
#[derive(Debug, Clone, Serialize)]
pub struct ChainProjection {
    pub spec: SpecRow,
    pub revision: Option<SpecRevisionRow>,
    pub requirements: Vec<SpecRequirementRow>,
    pub segments: Vec<ChainSegment>,
    /// 关联收件箱中仍未裁定的条目数（与其他视图同一口径）。
    pub pending: i64,
    /// 该需求未决知识卡数；与知识页共用 [`Store::count_pending_kn_cards`]（FR-KN-15）。
    pub knowledge_pending: i64,
}
