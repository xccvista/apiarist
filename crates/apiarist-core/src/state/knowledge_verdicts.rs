//! Store 领域方法：知识真值裁决（`kn_verdicts`，v29）。
//!
//! Store 只做三类守卫：存在性、乐观并发、证据 hash 冻结；「迁移是否合法 /
//! 证据够不够 / 取代目标是否已裁决」由判定纯函数与业务门面负责，Store 不判语义
//! （16 号文 §6.2）。

use super::*;
use anyhow::{Context, Result};
use rusqlite::{params, OptionalExtension};

const KN_VERDICT_COLUMNS: &str =
    "card_id, status, superseded_by, evidence_asset, evidence_hash, decided_by, decided_at, note";

impl Store {
    /// 升 / 改 / 撤回裁决。乐观并发：`from_status` 为 `None` 表示新建（无记录 → 有记录）。
    /// `evidence_hash` 由本方法从 `assets.content_hash` 读出后当场冻结，不接受调用方传入。
    pub fn set_kn_verdict(&self, input: KnVerdictInput<'_>) -> Result<KnVerdictRow> {
        let KnVerdictInput {
            card_id,
            status,
            from_status,
            superseded_by,
            evidence_asset,
            decided_by,
            note,
        } = input;
        anyhow::ensure!(
            matches!(
                status,
                "unverified" | "confirmed" | "rejected" | "superseded"
            ),
            "裁决状态取值：unverified | confirmed | rejected | superseded"
        );
        anyhow::ensure!(
            matches!(decided_by, "user" | "kernel") || decided_by.starts_with("capability:"),
            "裁决方取值：user | kernel | capability:<id>"
        );
        anyhow::ensure!(
            status != "unverified" || from_status.is_some(),
            "无记录即未裁决，无需创建裁决"
        );
        self.get_kn_card(card_id)?
            .with_context(|| format!("知识卡不存在: {card_id}"))?;
        // confirmed / rejected 必须带证据资产；evidence_asset 有传（如 supersede 保留证据）就冻结其 hash。
        let mut evidence_hash: Option<String> = None;
        if matches!(status, "confirmed" | "rejected") {
            anyhow::ensure!(
                evidence_asset.is_some(),
                "升为「{status}」必须提供证据资产（实验代码或产物）"
            );
        }
        if let Some(asset) = evidence_asset {
            let conn = self.conn();
            let hash: Option<Option<String>> = conn
                .query_row(
                    "SELECT a.content_hash FROM assets a JOIN kn_snapshots s ON s.project_id=a.project_id
                     JOIN kn_cards c ON c.snapshot_id=s.id WHERE a.id=?1 AND c.id=?2",
                    params![asset, card_id],
                    |r| r.get(0),
                )
                .optional()?;
            anyhow::ensure!(hash.is_some(), "资产不存在: {asset}");
            let hash = hash.flatten().filter(|h| !h.is_empty());
            anyhow::ensure!(
                hash.is_some(),
                "证据资产尚未冻结 hash，无法作为确证依据: {asset}"
            );
            evidence_hash = hash;
        }
        // 撤回（目标 unverified）：清空证据与取代边——保留行不删行，读侧才能区分
        // 「从未裁决」与「裁决被撤回」（16 号文 §4.1 硬规矩 3）。
        let (superseded_by, evidence_asset) = if status == "unverified" {
            (None, None)
        } else {
            (superseded_by, evidence_asset)
        };
        {
            let conn = self.conn();
            let n = match from_status {
                None => conn.execute(
                    "INSERT INTO kn_verdicts(card_id, status, superseded_by, evidence_asset, evidence_hash, decided_by, decided_at, note)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                     ON CONFLICT(card_id) DO NOTHING",
                    params![
                        card_id,
                        status,
                        superseded_by,
                        evidence_asset,
                        evidence_hash,
                        decided_by,
                        now_ms(),
                        note
                    ],
                )?,
                Some(from) => conn.execute(
                    "UPDATE kn_verdicts
                     SET status = ?2, superseded_by = ?3, evidence_asset = ?4, evidence_hash = ?5,
                         decided_by = ?6, decided_at = ?7, note = ?8
                     WHERE card_id = ?1 AND status = ?9",
                    params![
                        card_id,
                        status,
                        superseded_by,
                        evidence_asset,
                        evidence_hash,
                        decided_by,
                        now_ms(),
                        note,
                        from
                    ],
                )?,
            };
            anyhow::ensure!(n > 0, "知识卡裁决已被其他操作修改，请刷新后重试");
        }
        let conn = self.conn();
        conn.query_row(
            &format!("SELECT {KN_VERDICT_COLUMNS} FROM kn_verdicts WHERE card_id = ?1"),
            params![card_id],
            kn_verdict_from_row,
        )
        .optional()?
        .context("知识卡裁决写入后读不回")
    }

    /// 一张卡的活裁决；`None` = 从未裁决（区别于撤回——撤回会留下 `unverified` 行）。
    pub fn get_kn_verdict(&self, card_id: &str) -> Result<Option<KnVerdictRow>> {
        let conn = self.conn();
        let row = conn
            .query_row(
                &format!("SELECT {KN_VERDICT_COLUMNS} FROM kn_verdicts WHERE card_id = ?1"),
                params![card_id],
                kn_verdict_from_row,
            )
            .optional()?;
        Ok(row)
    }

    /// 按状态分页列出裁决（`status` 为 `None` = 全部状态）。
    pub fn list_kn_verdicts(
        &self,
        status: Option<&str>,
        limit: i64,
        offset: i64,
    ) -> Result<Vec<KnVerdictRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {KN_VERDICT_COLUMNS} FROM kn_verdicts
             WHERE (?1 IS NULL OR status = ?1)
             ORDER BY decided_at DESC
             LIMIT ?2 OFFSET ?3"
        ))?;
        let rows = stmt
            .query_map(params![status, limit, offset], kn_verdict_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 失效链反查：某资产当前作为证据的全部裁决（走 idx_kn_verdicts_evidence 部分索引）。
    pub fn list_verdicts_by_evidence(&self, asset_id: &str) -> Result<Vec<KnVerdictRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(&format!(
            "SELECT {KN_VERDICT_COLUMNS} FROM kn_verdicts
             WHERE evidence_asset = ?1
             ORDER BY decided_at DESC"
        ))?;
        let rows = stmt
            .query_map(params![asset_id], kn_verdict_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// 项目 / 需求范围列表（供 `knowledge/verdict/list`）：SQL join，不在门面内存过滤。
    pub fn list_kn_verdicts_for_project(
        &self,
        project_id: &str,
        spec_id: Option<&str>,
    ) -> Result<Vec<KnVerdictRow>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT v.card_id, v.status, v.superseded_by, v.evidence_asset, v.evidence_hash,
                    v.decided_by, v.decided_at, v.note
             FROM kn_verdicts v
             JOIN kn_cards c ON c.id = v.card_id
             JOIN kn_snapshots s ON s.id = c.snapshot_id
             WHERE s.project_id = ?1 AND (?2 IS NULL OR s.spec_id = ?2)
             ORDER BY v.decided_at DESC",
        )?;
        let rows = stmt
            .query_map(params![project_id, spec_id], kn_verdict_from_row)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }
}
