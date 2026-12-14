//! Store 领域方法：结构化出处（`kn_provenance`，v29）。
//!
//! **W1 边界：本波无生产调用方**（U-9 未裁定写路径接线）——方法先行交付、
//! 仅测试覆盖；不要据此把生产写路径接上，接线时机另行裁定（16 号文 §3.3）。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

const KN_PROVENANCE_COLUMNS: &str =
    "id, card_id, kind, ref_id, doc_hash, quote_text, quote_offset, verified_at, verify_mode, created_at";

impl Store {
    /// 追加一条出处行。`verify_mode` 不写：让 DB `DEFAULT 'pending'` 生效，
    /// 不在 Rust 侧重复默认值（W2 逐字校验器再推进它）。
    pub fn add_kn_provenance(&self, input: KnProvenanceInput<'_>) -> Result<KnProvenanceRow> {
        let KnProvenanceInput {
            card_id,
            kind,
            ref_id,
            doc_hash,
            quote_text,
            quote_offset,
            verified_at,
        } = input;
        anyhow::ensure!(
            matches!(
                kind,
                "source" | "snapshot_doc" | "asset" | "web" | "message"
            ),
            "出处类型取值：source | snapshot_doc | asset | web | message"
        );
        anyhow::ensure!(!quote_text.is_empty(), "出处引文（quote_text）不能为空");
        self.get_kn_card(card_id)?
            .with_context(|| format!("知识卡不存在: {card_id}"))?;
        let id = {
            let conn = self.conn();
            conn.execute(
                "INSERT INTO kn_provenance(card_id, kind, ref_id, doc_hash, quote_text, quote_offset, verified_at, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    card_id,
                    kind,
                    ref_id,
                    doc_hash,
                    quote_text,
                    quote_offset,
                    verified_at,
                    now_ms()
                ],
            )?;
            conn.last_insert_rowid()
        };
        let conn = self.conn();
        conn.query_row(
            &format!("SELECT {KN_PROVENANCE_COLUMNS} FROM kn_provenance WHERE id = ?1"),
            params![id],
            kn_provenance_from_row,
        )
        .optional()?
        .context("出处行写入后读不回")
    }

    /// 按卡查（追加序）。
    pub fn list_kn_provenance(&self, card_id: &str) -> Result<Vec<KnProvenanceRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {KN_PROVENANCE_COLUMNS} FROM kn_provenance
             WHERE card_id = ?1 ORDER BY id ASC"
        ))?;
        let rows = stmt
            .query_map(params![card_id], kn_provenance_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 按 (kind, ref_id) 反查：某源文档 / 资产的全部出处（失效链反查用，
    /// 走 idx_kn_provenance_ref）。
    pub fn list_kn_provenance_by_ref(
        &self,
        kind: &str,
        ref_id: &str,
    ) -> Result<Vec<KnProvenanceRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {KN_PROVENANCE_COLUMNS} FROM kn_provenance
             WHERE kind = ?1 AND ref_id = ?2 ORDER BY id ASC"
        ))?;
        let rows = stmt
            .query_map(params![kind, ref_id], kn_provenance_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
