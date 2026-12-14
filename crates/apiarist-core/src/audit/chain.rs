//! 审计：哈希链校验与告警。

use crate::state::{AuditRow, InboxItemInput, Store};

use anyhow::Result;

use serde_json::{json, Value};

use super::*;

/// 把一组审计行串成 hash 链，并逐条附加 `chain_seq` / `prev_hash` / `chain_hash`。
///
/// - 链顺序 = 传入数组顺序（`audit/export` 为 `at DESC, id DESC`）；
/// - 每条哈希覆盖前一条哈希与全部原始字段（含 `detail`），任何字段改动都会失配；
/// - 首个事件的 `prev_hash` 固定为 [`CHAIN_GENESIS`]。
pub fn chain_events(rows: &[AuditRow]) -> Vec<Value> {
    let mut prev = CHAIN_GENESIS.to_string();
    let mut out = Vec::with_capacity(rows.len());
    for (seq, row) in rows.iter().enumerate() {
        let material = chain_material(ChainMaterial {
            prev: &prev,
            id: &row.id,
            at: row.at,
            session_id: row.session_id.as_deref().unwrap_or(""),
            action: &row.action,
            path: row.path.as_deref().unwrap_or(""),
            approval: row.approval.as_deref().unwrap_or(""),
            hash_before: row.hash_before.as_deref().unwrap_or(""),
            hash_after: row.hash_after.as_deref().unwrap_or(""),
            detail: &row.detail,
        });
        let hash = sha256_hex(material.as_bytes());
        let mut ev = serde_json::to_value(row).unwrap_or_else(|_| json!({}));
        ev["chain_seq"] = json!(seq);
        ev["prev_hash"] = json!(prev);
        ev["chain_hash"] = json!(hash);
        prev = hash;
        out.push(ev);
    }
    out
}

/// 回读校验导出的 hash 链；不信任导出里的 `prev_hash` / `chain_hash`，全部重算。
pub fn verify_chain(events: &[Value]) -> ChainVerifyReport {
    let mut prev = CHAIN_GENESIS.to_string();
    for (i, ev) in events.iter().enumerate() {
        let Some(id) = ev.get("id").and_then(Value::as_str) else {
            return broken(i, &prev, "事件缺少 id");
        };
        let Some(at) = ev.get("at").and_then(Value::as_i64) else {
            return broken(i, &prev, "事件缺少 at");
        };
        let Some(seq) = ev.get("chain_seq").and_then(Value::as_i64) else {
            return broken(i, &prev, "事件缺少 chain_seq");
        };
        if seq != i as i64 {
            return broken(i, &prev, "chain_seq 与数组顺序不一致");
        }
        let Some(declared_prev) = ev.get("prev_hash").and_then(Value::as_str) else {
            return broken(i, &prev, "事件缺少 prev_hash");
        };
        if declared_prev != prev {
            return broken(i, &prev, "prev_hash 与上一条链头不一致");
        }
        let detail = ev.get("detail").cloned().unwrap_or(Value::Null);
        let material = chain_material(ChainMaterial {
            prev: &prev,
            id,
            at,
            session_id: ev.get("session_id").and_then(Value::as_str).unwrap_or(""),
            action: ev.get("action").and_then(Value::as_str).unwrap_or(""),
            path: ev.get("path").and_then(Value::as_str).unwrap_or(""),
            approval: ev.get("approval").and_then(Value::as_str).unwrap_or(""),
            hash_before: ev.get("hash_before").and_then(Value::as_str).unwrap_or(""),
            hash_after: ev.get("hash_after").and_then(Value::as_str).unwrap_or(""),
            detail: &detail,
        });
        let expected = sha256_hex(material.as_bytes());
        let Some(declared) = ev.get("chain_hash").and_then(Value::as_str) else {
            return broken(i, &prev, "事件缺少 chain_hash");
        };
        if declared != expected {
            return broken(i, &prev, "内容与 chain_hash 不匹配（疑似篡改）");
        }
        prev = expected;
    }
    ChainVerifyReport {
        ok: true,
        checked: events.len(),
        broken_at: None,
        reason: None,
        head: prev,
    }
}

/// 链校验失败时写入收件箱 notice 并记 `audit.chain.broken`；返回收件箱条目 id。
///
/// 告警本身是 best-effort：写失败不覆盖校验结论。
pub fn alert_broken_chain(
    store: &Store,
    project_id: &str,
    report: &ChainVerifyReport,
) -> Result<String> {
    let reason = report
        .reason
        .clone()
        .unwrap_or_else(|| "审计链校验失败".into());
    let item = store.create_inbox_item(InboxItemInput {
        project_id,
        session_id: None,
        kind: "notice",
        title: "审计链校验失败",
        reason: Some(&reason),
        risk: "high",
        payload: Some(&json!({
            "checked": report.checked,
            "broken_at": report.broken_at,
            "reason": reason,
            "head": report.head,
        })),
        source: Some("audit/verify"),
    })?;
    let mut ev = AuditEvent::new(None, "audit.chain.broken");
    ev.detail = Some(json!({
        "inbox_id": item.id,
        "checked": report.checked,
        "broken_at": report.broken_at,
        "reason": reason,
        "head": report.head,
    }));
    record(store, ev);
    Ok(item.id)
}

pub(crate) fn broken(index: usize, head: &str, reason: &str) -> ChainVerifyReport {
    ChainVerifyReport {
        ok: false,
        checked: index,
        broken_at: Some(index),
        reason: Some(reason.to_string()),
        head: head.to_string(),
    }
}

/// 哈希链单条的原文：字段声明顺序**就是**哈希内容的拼接顺序，
/// 任何调整（含新增字段改位）都会使既有链全部失配——改这里等于改协议。
#[derive(Debug, Clone, Copy)]
pub(crate) struct ChainMaterial<'a> {
    pub prev: &'a str,
    pub id: &'a str,
    pub at: i64,
    pub session_id: &'a str,
    pub action: &'a str,
    pub path: &'a str,
    pub approval: &'a str,
    pub hash_before: &'a str,
    pub hash_after: &'a str,
    pub detail: &'a Value,
}

pub(crate) fn chain_material(m: ChainMaterial<'_>) -> String {
    let ChainMaterial {
        prev,
        id,
        at,
        session_id,
        action,
        path,
        approval,
        hash_before,
        hash_after,
        detail,
    } = m;
    format!(
        "{prev}\n{id}\n{at}\n{session_id}\n{action}\n{path}\n{approval}\n{hash_before}\n{hash_after}\n{detail}"
    )
}
