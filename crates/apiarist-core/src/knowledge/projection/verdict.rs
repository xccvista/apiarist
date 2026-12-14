//! 真值裁决纯函数层：有效态判定 + 升态资格。零 IO、零 Store。
//!
//! - `effective_status` 读侧现算（D-2：`stale` 不落库），§7.2 六级优先级
//!   **就是代码顺序**；判定不了就是 `Stale`，不产生错误路径。
//! - `check_upgrade` 返回 `VerdictReject` 原因枚举；中文文案翻译在业务门面
//!   （16 号文 §8），纯函数不产文案、不返回 `anyhow`。

/// 裁决表里读出来的写入态（不含 stale）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredVerdict {
    Unverified,
    Confirmed,
    Rejected,
    Superseded,
}

/// 证据锚点分类（对应 `kn_provenance.kind`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorKind {
    Source,
    SnapshotDoc,
    Asset,
    Web,
    Message,
}

/// 一条证据锚点的现场事实。由调用方（业务门面）从库里查好后灌进来。
#[derive(Debug, Clone)]
pub struct AnchorFacts {
    pub kind: AnchorKind,
    /// 锚点行还在不在。
    pub found: bool,
    pub recorded_hash: Option<String>,
    pub current_hash: Option<String>,
    /// snapshot_doc：快照 status='locked'；asset：state 未 tombstone/deleted。
    pub anchor_live: bool,
}

/// 证据链现场事实（`kn_verdicts.evidence_asset` 驱动）。
#[derive(Debug, Clone)]
pub struct EvidenceFacts {
    pub asset_found: bool,
    /// 旧裁决冻结值（新建时无）；升态资格判的是 `current_hash`。
    pub recorded_hash: Option<String>,
    /// `assets.content_hash` 现值。
    pub current_hash: Option<String>,
    /// state ∈ ('artifact','archived')——scratch / tombstone / deleted 均 false。
    pub asset_live: bool,
}

/// 取代目标现场事实（`check_upgrade` 用）。
#[derive(Debug, Clone, Copy)]
pub struct SupersedeFacts {
    pub target_found: bool,
    pub target_has_verdict: bool,
}

/// 读侧降级原因（D-2：不落库）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaleReason {
    SourceChanged,
    SnapshotRevoked,
    AssetChanged,
    AssetGone,
    EvidenceGone,
    SupersedeTargetMissing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectiveVerdict {
    Stored(StoredVerdict),
    Stale {
        from: StoredVerdict,
        reason: StaleReason,
    },
}

/// 升态资格的拒绝原因；中文文案翻译在业务门面（16 号文 §8），纯函数不产文案。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerdictReject {
    /// 当前没有裁决记录（撤回不了、也谈不上被取代）。
    NoRecord,
    /// 已是目标态。
    SameState,
    /// 已取代——终态。
    Terminal,
    /// confirmed↔rejected 不可直改，须先撤回。
    DirectFlip,
    /// 当前卡尚未有 confirmed/rejected 裁决，不能被取代。
    CurrentNotVerdicted,
    /// 未提供证据资产。
    EvidenceMissing,
    /// 证据资产不存在或已不活（门面查库取细节再选文案）。
    EvidenceNotLive,
    /// 证据资产没有冻结 hash。
    EvidenceNoHash,
    /// 取代目标不存在。
    SupersedeTargetMissing,
    /// 取代目标尚无裁决。
    SupersedeTargetUnverdicted,
}

/// 读侧现算（D-2）。优先级即代码顺序（16 号文 §7.2）。
pub fn effective_status(
    stored: StoredVerdict,
    evidence: Option<&EvidenceFacts>,
    anchors: &[AnchorFacts],
    supersede_target_found: bool,
) -> EffectiveVerdict {
    // 1. 未裁决本来就不进正文，失效判定对它无意义——不看任何锚点。
    if stored == StoredVerdict::Unverified {
        return EffectiveVerdict::Stored(stored);
    }
    // 2. 终态只查取代目标。
    if stored == StoredVerdict::Superseded {
        return if supersede_target_found {
            EffectiveVerdict::Stored(stored)
        } else {
            stale(stored, StaleReason::SupersedeTargetMissing)
        };
    }
    // 3. evidence 缺失或资产行不在 → EvidenceGone。
    let Some(f) = evidence else {
        return stale(stored, StaleReason::EvidenceGone);
    };
    if !f.asset_found {
        return stale(stored, StaleReason::EvidenceGone);
    }
    // 4. 资产已回收（tombstone / deleted / scratch）。
    if !f.asset_live {
        return stale(stored, StaleReason::AssetGone);
    }
    // 5. hash 不符、或任一为 None——无法核验即视为过期，宁可少渲染。
    let hash_ok = match (&f.recorded_hash, &f.current_hash) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    };
    if !hash_ok {
        return stale(stored, StaleReason::AssetChanged);
    }
    // 6. 逐条 anchors 取第一条命中（可复现；不做「最严重优先」排序）。
    for a in anchors {
        if let Some(reason) = anchor_stale_reason(a) {
            return stale(stored, reason);
        }
    }
    EffectiveVerdict::Stored(stored)
}

fn stale(from: StoredVerdict, reason: StaleReason) -> EffectiveVerdict {
    EffectiveVerdict::Stale { from, reason }
}

/// 单条锚点到失效原因的映射；`pub(super)` 仅供 tests 子模块直测。
/// web / message 不参与失效链（message 不可变、web 无本地 hash 可比，16 号文 §3.3）。
pub(super) fn anchor_stale_reason(a: &AnchorFacts) -> Option<StaleReason> {
    match a.kind {
        AnchorKind::Web | AnchorKind::Message => None,
        AnchorKind::Source => {
            if !a.found || !a.anchor_live || a.recorded_hash != a.current_hash {
                Some(StaleReason::SourceChanged)
            } else {
                None
            }
        }
        AnchorKind::SnapshotDoc => {
            if !a.found || !a.anchor_live {
                Some(StaleReason::SnapshotRevoked)
            } else if a.recorded_hash != a.current_hash {
                Some(StaleReason::SourceChanged)
            } else {
                None
            }
        }
        AnchorKind::Asset => {
            if !a.found || !a.anchor_live {
                Some(StaleReason::AssetGone)
            } else if a.recorded_hash != a.current_hash {
                Some(StaleReason::AssetChanged)
            } else {
                None
            }
        }
    }
}

/// 升态资格（16 号文 §5.2）。`current` 为 `None` = 无现记录。
/// 全部语义守卫（confirmed↔rejected 不可直改、superseded 终态、取代目标须
/// 有裁决）都在这里；证据只判「在 + 活 + hash 已冻结」，失效判定归
/// `effective_status`。
pub fn check_upgrade(
    current: Option<StoredVerdict>,
    target: StoredVerdict,
    evidence: Option<&EvidenceFacts>,
    supersede: Option<&SupersedeFacts>,
) -> Result<(), VerdictReject> {
    if current == Some(target) {
        return Err(VerdictReject::SameState);
    }
    if current == Some(StoredVerdict::Superseded) {
        return Err(VerdictReject::Terminal);
    }
    match target {
        // 撤回：只要求已有记录（保留行不删行）；无证据要求。
        StoredVerdict::Unverified => {
            if current.is_none() {
                return Err(VerdictReject::NoRecord);
            }
            Ok(())
        }
        // confirmed / rejected：断言与否定都要证据，且不可互改。
        StoredVerdict::Confirmed | StoredVerdict::Rejected => {
            if matches!(
                current,
                Some(StoredVerdict::Confirmed) | Some(StoredVerdict::Rejected)
            ) {
                return Err(VerdictReject::DirectFlip);
            }
            check_evidence(evidence)
        }
        // superseded：本卡须已有裁决；取代目标须存在且有裁决。
        StoredVerdict::Superseded => {
            if !matches!(
                current,
                Some(StoredVerdict::Confirmed) | Some(StoredVerdict::Rejected)
            ) {
                return Err(VerdictReject::CurrentNotVerdicted);
            }
            match supersede {
                None => Err(VerdictReject::SupersedeTargetMissing),
                Some(f) if !f.target_found => Err(VerdictReject::SupersedeTargetMissing),
                Some(f) if !f.target_has_verdict => Err(VerdictReject::SupersedeTargetUnverdicted),
                Some(_) => Ok(()),
            }
        }
    }
}

fn check_evidence(evidence: Option<&EvidenceFacts>) -> Result<(), VerdictReject> {
    let Some(f) = evidence else {
        return Err(VerdictReject::EvidenceMissing);
    };
    if !f.asset_found || !f.asset_live {
        return Err(VerdictReject::EvidenceNotLive);
    }
    match f.current_hash.as_deref() {
        Some(h) if !h.is_empty() => Ok(()),
        _ => Err(VerdictReject::EvidenceNoHash),
    }
}
