//! 状态库建表脚本：v29（知识真值裁决与结构化出处，W1）。

/// v29：知识真值裁决（`kn_verdicts`）与结构化出处（`kn_provenance`）。
///
/// - `kn_verdicts` 一卡一条活裁决，主键即 `card_id`，历史留痕走只追加的 `audit_events`；
/// - `status` 只存**写入态**：`stale` 由 `knowledge/projection/verdict.rs` 读侧现算，不落库；
/// - `evidence_hash` 是**升态当时冻结**的资产 sha256，与 `kn_provenance.doc_hash` 同一失效链；
/// - 两张表都随 `kn_cards` 级联删除：卡没了，它的裁决与出处同时失去意义。
pub(crate) const MIGRATION_V29: &str = r#"
CREATE TABLE IF NOT EXISTS kn_verdicts (
    card_id        TEXT PRIMARY KEY REFERENCES kn_cards(id) ON DELETE CASCADE,
    status         TEXT NOT NULL CHECK(status IN ('unverified','confirmed','rejected','superseded')),
    superseded_by  TEXT,
    evidence_asset TEXT,
    evidence_hash  TEXT,
    decided_by     TEXT NOT NULL,
    decided_at     INTEGER NOT NULL,
    note           TEXT
);
CREATE INDEX IF NOT EXISTS idx_kn_verdicts_status ON kn_verdicts(status);
CREATE INDEX IF NOT EXISTS idx_kn_verdicts_evidence
    ON kn_verdicts(evidence_asset, evidence_hash) WHERE evidence_asset IS NOT NULL;

CREATE TABLE IF NOT EXISTS kn_provenance (
    id            INTEGER PRIMARY KEY AUTOINCREMENT,
    card_id       TEXT NOT NULL REFERENCES kn_cards(id) ON DELETE CASCADE,
    kind          TEXT NOT NULL CHECK(kind IN ('source','snapshot_doc','asset','web','message')),
    ref_id        TEXT,
    doc_hash      TEXT,
    quote_text    TEXT NOT NULL,
    quote_offset  INTEGER,
    verified_at   INTEGER,
    verify_mode   TEXT NOT NULL DEFAULT 'pending' CHECK(verify_mode IN ('exact','normalized','pending')),
    created_at    INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_kn_provenance_card ON kn_provenance(card_id);
CREATE INDEX IF NOT EXISTS idx_kn_provenance_ref ON kn_provenance(kind, ref_id);
"#;
