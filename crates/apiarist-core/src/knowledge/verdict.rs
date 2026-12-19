//! 知识：真值裁决业务门面（IO 编排 + 升态守卫 + 审计留痕）。
//!
//! 语义守卫（confirmed↔rejected 不可直改、superseded 终态、取代目标须有裁决）
//! 全部由 `projection::check_upgrade` 纯函数判定，本门面只把 `VerdictReject`
//! 翻成 16 号文 §8 的中文文案。W1 不走审批、不用写意图（U-4），不写收件箱
//! （16 号文 §9.2）。

use crate::audit::{self, AuditEvent};
use crate::knowledge::projection::{
    check_upgrade, effective_status, EffectiveVerdict, EvidenceFacts, StoredVerdict,
    SupersedeFacts, VerdictReject,
};
use crate::state::{KnVerdictInput, KnVerdictRow, Store};
use anyhow::{anyhow, Result};
use serde_json::json;

/// 库内写入态 → 写入态枚举；库内容损坏视为错误。
fn parse_stored(status: &str) -> Option<StoredVerdict> {
    match status {
        "unverified" => Some(StoredVerdict::Unverified),
        "confirmed" => Some(StoredVerdict::Confirmed),
        "rejected" => Some(StoredVerdict::Rejected),
        "superseded" => Some(StoredVerdict::Superseded),
        _ => None,
    }
}

/// 证据链事实：recorded = 冻结值（旧裁决），current = assets 现值。
fn evidence_facts(
    store: &Store,
    project_id: &str,
    asset_id: Option<&str>,
    recorded: Option<&String>,
) -> Result<Option<EvidenceFacts>> {
    let Some(asset_id) = asset_id else {
        return Ok(None);
    };
    let asset = store
        .get_asset(asset_id)?
        .filter(|a| a.project_id == project_id);
    Ok(Some(EvidenceFacts {
        asset_found: asset.is_some(),
        recorded_hash: recorded.cloned(),
        current_hash: asset.as_ref().and_then(|a| a.content_hash.clone()),
        asset_live: asset
            .as_ref()
            .is_some_and(|a| a.state == "artifact" || a.state == "archived"),
    }))
}

/// `VerdictReject` → 16 号文 §8 中文文案；`EvidenceNotLive` 查库取细节再选文案。
fn reject_error(
    store: &Store,
    reject: VerdictReject,
    status: &str,
    evidence_asset: Option<&str>,
    superseded_by: Option<&str>,
) -> anyhow::Error {
    match reject {
        VerdictReject::NoRecord => anyhow!("无记录即未裁决，无需创建裁决"),
        VerdictReject::SameState => {
            anyhow!("该知识卡已是「{status}」，无需重复裁决")
        }
        VerdictReject::Terminal => {
            anyhow!("已取代的裁决是终态，不可修改；如需重启该结论请新建知识卡")
        }
        VerdictReject::DirectFlip => {
            anyhow!("确证与否定之间不能直接改写，请先撤回裁决")
        }
        VerdictReject::CurrentNotVerdicted => {
            anyhow!("取代前本卡须已有确证或否定裁决")
        }
        VerdictReject::EvidenceMissing => {
            anyhow!("升为「{status}」必须提供证据资产（实验代码或产物）")
        }
        VerdictReject::EvidenceNoHash => anyhow!(
            "证据资产尚未冻结 hash，无法作为确证依据: {}",
            evidence_asset.unwrap_or("")
        ),
        VerdictReject::EvidenceNotLive => {
            let id = evidence_asset.unwrap_or("");
            match store.get_asset(id) {
                Ok(None) => anyhow!("资产不存在: {id}"),
                Ok(Some(a)) if a.state == "scratch" => {
                    anyhow!("证据资产仍是草稿态（scratch），不能作为确证依据: {id}")
                }
                Ok(Some(_)) => {
                    anyhow!("证据资产已删除或已进墓碑，无法作为确证依据: {id}")
                }
                Err(e) => e,
            }
        }
        VerdictReject::SupersedeTargetMissing => {
            anyhow!("取代目标知识卡不存在: {}", superseded_by.unwrap_or(""))
        }
        VerdictReject::SupersedeTargetUnverdicted => anyhow!(
            "取代目标尚未经裁决，不能取代已确证的结论: {}",
            superseded_by.unwrap_or("")
        ),
    }
}

/// 升 / 改 / 撤回裁决。D-3：`decided_by` 不作为入参暴露——内核在此固定写 "user"。
pub fn decide_verdict(
    store: &Store,
    card_id: &str,
    status: &str,
    evidence_asset: Option<&str>,
    superseded_by: Option<&str>,
    note: Option<&str>,
) -> Result<KnVerdictRow> {
    anyhow::ensure!(
        status != "stale",
        "stale 由内核按证据 hash 现算，不能作为裁决提交"
    );
    anyhow::ensure!(
        status == "superseded" || superseded_by.is_none(),
        "取代目标仅在 status=superseded 时使用"
    );
    let target = parse_stored(status)
        .ok_or_else(|| anyhow!("裁决状态取值：unverified | confirmed | rejected | superseded"))?;
    let card = store
        .get_kn_card(card_id)?
        .ok_or_else(|| anyhow!("知识卡不存在: {card_id}"))?;
    let snapshot = store
        .get_kn_snapshot(&card.snapshot_id)?
        .ok_or_else(|| anyhow!("知识卡所属快照不存在"))?;
    if let Some(asset_id) = evidence_asset {
        if let Some(asset) = store.get_asset(asset_id)? {
            anyhow::ensure!(
                asset.project_id == snapshot.project_id,
                "证据资产不存在或不属于该项目"
            );
        }
    }
    let current = store.get_kn_verdict(card_id)?;
    let current_stored = current.as_ref().and_then(|r| parse_stored(&r.status));
    let evidence = evidence_facts(
        store,
        &snapshot.project_id,
        evidence_asset,
        current.as_ref().and_then(|r| r.evidence_hash.as_ref()),
    )?;
    let supersede = match superseded_by {
        None => None,
        Some(tid) => {
            let target_card = store.get_kn_card(tid)?;
            if let Some(other) = &target_card {
                anyhow::ensure!(
                    store
                        .get_kn_snapshot(&other.snapshot_id)?
                        .is_some_and(|s| s.project_id == snapshot.project_id),
                    "取代目标不存在或不属于该项目"
                );
            }
            let target_verdict = store.get_kn_verdict(tid)?;
            Some(SupersedeFacts {
                target_found: target_card.is_some(),
                target_has_verdict: target_verdict.is_some(),
            })
        }
    };
    if let Err(reject) = check_upgrade(
        current_stored,
        target,
        evidence.as_ref(),
        supersede.as_ref(),
    ) {
        return Err(reject_error(
            store,
            reject,
            status,
            evidence_asset,
            superseded_by,
        ));
    }
    let from = current.as_ref().map(|r| r.status.clone());
    let row = store.set_kn_verdict(KnVerdictInput {
        card_id,
        status,
        from_status: from.as_deref(),
        superseded_by,
        evidence_asset,
        decided_by: "user",
        note,
    })?;
    // 审计即历史（D-1 的代价）：detail 必须同时含 from 与 to，缺一个就不可回放。
    let from_label = match from {
        Some(s) => s,
        None => "none".to_owned(),
    };
    let mut ev = AuditEvent::new(None, "knowledge.verdict.decide");
    ev.detail = Some(json!({
        "card_id": row.card_id,
        "from": from_label,
        "to": row.status,
        "evidence_asset": row.evidence_asset,
        "evidence_hash": row.evidence_hash,
        "decided_by": row.decided_by,
        "superseded_by": row.superseded_by,
    }));
    audit::record(store, ev);
    Ok(row)
}

/// 项目 / 需求范围的裁决列表 + 读侧现算有效态（RPC `knowledge/verdict/list` 数据源）。
pub fn list_verdicts(
    store: &Store,
    project_id: &str,
    spec_id: Option<&str>,
) -> Result<Vec<(KnVerdictRow, EffectiveVerdict)>> {
    let rows = store.list_kn_verdicts_for_project(project_id, spec_id)?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let stored = parse_stored(&row.status)
            .ok_or_else(|| anyhow!("库内裁决状态非法（数据损坏）: {}", row.status))?;
        let evidence = evidence_facts(
            store,
            project_id,
            row.evidence_asset.as_deref(),
            row.evidence_hash.as_ref(),
        )?;
        let anchors = store.kn_anchor_facts(&row.card_id)?;
        let supersede_target_found = match row.superseded_by.as_deref() {
            None => true,
            Some(tid) => match store.get_kn_card(tid)? {
                Some(c) => store
                    .get_kn_snapshot(&c.snapshot_id)?
                    .is_some_and(|s| s.project_id == project_id),
                None => false,
            },
        };
        let effective =
            effective_status(stored, evidence.as_ref(), &anchors, supersede_target_found);
        out.push((row, effective));
    }
    Ok(out)
}
