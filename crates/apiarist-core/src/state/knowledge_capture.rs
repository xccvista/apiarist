//! 建卡和 v33 升级共用原文核验。数据缺口可隔离，数据库错误必须回滚。
use super::knowledge_anchors::Citation;
use super::*;
use serde_json::Value;
use std::collections::HashSet;

fn citations(value: Option<&Value>) -> serde_json::Result<Vec<Citation>> {
    let Some(value) = value else {
        return Ok(vec![]);
    };
    if let Some(items) = value.get("anchors") {
        return serde_json::from_value(items.clone());
    }
    if value.is_array() {
        return serde_json::from_value(value.clone());
    }
    if value.get("kind").is_some() {
        return serde_json::from_value(value.clone()).map(|v| vec![v]);
    }
    // 历史 source/seq 只供展示，不能据此补造引用。
    Ok(vec![])
}

fn normalize(conn: &Connection, card: &str, items: Vec<Citation>, legacy: bool) -> Result<()> {
    let mut unique = HashSet::new();
    let mut verified = Vec::new();
    for item in items {
        if !unique.insert(item.clone()) {
            continue;
        }
        let facts = item.facts(conn, card, legacy)?;
        if !facts.found || !facts.anchor_live || facts.current_hash.is_none() {
            if legacy {
                return record(conn, card, "invalid", 0);
            }
            anyhow::bail!("知识出处无法核验，请检查归属、可用状态、摘要和 UTF-8 引文区间");
        }
        verified.push(item);
    }
    for item in &verified {
        let at = now_ms();
        let args = params![
            card,
            item.kind,
            item.ref_id,
            item.doc_hash,
            item.quote_text,
            item.quote_offset,
            at
        ];
        let n = conn.execute(
            "UPDATE kn_provenance SET verify_mode='exact',verified_at=?7 WHERE card_id=?1
        AND kind=?2 AND ref_id=?3 AND doc_hash=?4 AND quote_text=?5 AND quote_offset=?6",
            args,
        )?;
        if n == 0 {
            conn.execute("INSERT INTO kn_provenance(card_id,kind,ref_id,doc_hash,quote_text,quote_offset,verified_at,created_at,verify_mode)
                VALUES (?1,?2,?3,?4,?5,?6,?7,?7,'exact')",args)?;
        }
    }
    record(
        conn,
        card,
        if verified.is_empty() {
            "gap"
        } else {
            "verified"
        },
        verified.len(),
    )
}

fn record(conn: &Connection, card: &str, outcome: &str, count: usize) -> Result<()> {
    conn.execute(
        "INSERT INTO kn_origin_checks(card_id,outcome,anchor_count) VALUES (?1,?2,?3)",
        params![card, outcome, i64::try_from(count)?],
    )?;
    Ok(())
}

pub(super) fn capture(conn: &Connection, card: &str, value: Option<&Value>) -> Result<()> {
    let items = citations(value).context("知识出处格式无效，请提供完整的结构化引用")?;
    normalize(conn, card, items, false)
}

pub(super) fn migrate(conn: &Connection) -> Result<()> {
    let mut stmt = conn.prepare(
        "SELECT c.id,c.provenance_json FROM kn_cards c
        WHERE NOT EXISTS (SELECT 1 FROM kn_origin_checks o WHERE o.card_id=c.id)",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let card: String = row.get(0)?;
        let raw: Option<String> = row.get(1)?;
        let parsed = raw
            .as_deref()
            .map(serde_json::from_str::<Value>)
            .transpose();
        match parsed.and_then(|v| citations(v.as_ref())) {
            Ok(items) => normalize(conn, &card, items, true)?,
            Err(_) => record(conn, &card, "invalid", 0)?,
        }
    }
    Ok(())
}
