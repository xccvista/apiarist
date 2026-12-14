//! 知识域行结构（从 types_records.rs 按职责拆出：知识投影各表的行类型）。

use serde::Serialize;

/// 源文档工作副本（可编辑；保存只标 dirty）。
#[derive(Debug, Clone, Serialize)]
pub struct KnSourceRow {
    pub id: String,
    pub project_id: String,
    pub spec_id: String,
    pub name: String,
    pub path: Option<String>,
    pub body: String,
    pub content_hash: String,
    pub dirty: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

/// 只读快照。`status = locked` 时是当前定稿。
#[derive(Debug, Clone, Serialize)]
pub struct KnSnapshotRow {
    pub id: String,
    pub project_id: String,
    pub spec_id: String,
    pub seq: i64,
    pub status: String,
    pub content_hash: String,
    pub doc_count: i64,
    pub claims: Option<serde_json::Value>,
    pub author: String,
    pub note: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub card_count: i64,
    /// 已裁定（`finalized`）的知识卡数：原型「claim 已确认 / 总数」的分子。
    pub confirmed_count: i64,
}

/// 快照内的文档副本（只读）。
#[derive(Debug, Clone, Serialize)]
pub struct KnSnapshotDocRow {
    pub source_id: String,
    pub name: String,
    pub path: Option<String>,
    pub content_hash: String,
    pub body: String,
}

/// 知识卡；`status != 'finalized'` 计入待裁定。
#[derive(Debug, Clone, Serialize)]
pub struct KnCardRow {
    pub id: String,
    pub snapshot_id: String,
    pub title: String,
    pub body: String,
    pub status: String,
    pub provenance: Option<serde_json::Value>,
    pub created_at: i64,
}

/// 知识真值裁决（`kn_verdicts`）：一卡一条活裁决；`stale` 不落库、读侧现算（16 号文 D-2）。
#[derive(Debug, Clone, Serialize)]
pub struct KnVerdictRow {
    pub card_id: String,
    pub status: String,
    pub superseded_by: Option<String>,
    pub evidence_asset: Option<String>,
    pub evidence_hash: Option<String>,
    pub decided_by: String,
    pub decided_at: i64,
    pub note: Option<String>,
}

/// 结构化出处（`kn_provenance`）：只追加；W1 无生产写路径（16 号文 §3.3）。
#[derive(Debug, Clone, Serialize)]
pub struct KnProvenanceRow {
    pub id: i64,
    pub card_id: String,
    pub kind: String,
    pub ref_id: Option<String>,
    pub doc_hash: Option<String>,
    pub quote_text: String,
    pub quote_offset: Option<i64>,
    pub verified_at: Option<i64>,
    pub verify_mode: String,
    pub created_at: i64,
}

/// 未决知识卡（跨快照查询）；携带所属需求与快照水位，供知识页与需求链路共用。
#[derive(Debug, Clone, Serialize)]
pub struct PendingKnCardRow {
    pub id: String,
    pub snapshot_id: String,
    pub spec_id: String,
    pub spec_name: String,
    pub project_id: String,
    pub seq: i64,
    pub snapshot_status: String,
    pub title: String,
    pub body: String,
    pub status: String,
    pub provenance: Option<serde_json::Value>,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct KnowledgeSpecSummary {
    pub id: String,
    pub name: String,
    pub status: String,
    pub created_at: i64,
    pub source_count: i64,
    pub dirty_count: i64,
    pub locked_seq: Option<i64>,
    pub revoked_count: i64,
    pub card_count: i64,
    pub pending_count: i64,
}

/// 知识投影项目概览（知识页四张指标卡的数据源）。
#[derive(Debug, Clone, Serialize)]
pub struct KnowledgeSummary {
    pub project_id: String,
    pub max_seq: i64,
    pub source_count: i64,
    pub dirty_count: i64,
    pub locked_count: i64,
    pub revoked_count: i64,
    pub pending_count: i64,
    pub specs: Vec<KnowledgeSpecSummary>,
}
