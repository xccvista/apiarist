//! `effective_status` / `check_upgrade` 表驱动穷举（16 号文 §7.2 × §5.2）。

use super::super::verdict::{
    check_upgrade, effective_status, EffectiveVerdict, StaleReason, StoredVerdict, SupersedeFacts,
    VerdictReject,
};
use super::{anchor, evidence};
use crate::knowledge::projection::verdict::AnchorKind;

#[test]
fn effective_unverified_ignores_everything() {
    // 1 级：未裁决直返，锚点再坏也不看。
    let bad = vec![anchor(AnchorKind::Source, false, false, None, None)];
    assert_eq!(
        effective_status(StoredVerdict::Unverified, None, &bad, false),
        EffectiveVerdict::Stored(StoredVerdict::Unverified)
    );
}

#[test]
fn effective_superseded_checks_target() {
    // 2 级：终态只查取代目标。
    assert_eq!(
        effective_status(StoredVerdict::Superseded, None, &[], true),
        EffectiveVerdict::Stored(StoredVerdict::Superseded)
    );
    assert_eq!(
        effective_status(StoredVerdict::Superseded, None, &[], false),
        EffectiveVerdict::Stale {
            from: StoredVerdict::Superseded,
            reason: StaleReason::SupersedeTargetMissing,
        }
    );
}

#[test]
fn effective_evidence_gone() {
    // 3 级：evidence 缺失 / 资产行不在。
    let gone = evidence(false, false, None, None);
    for ev in [None, Some(&gone)] {
        assert_eq!(
            effective_status(StoredVerdict::Confirmed, ev, &[], true),
            EffectiveVerdict::Stale {
                from: StoredVerdict::Confirmed,
                reason: StaleReason::EvidenceGone,
            }
        );
    }
}

#[test]
fn effective_asset_gone() {
    // 4 级：资产已回收。
    let dead = evidence(true, false, Some("h"), Some("h"));
    assert_eq!(
        effective_status(StoredVerdict::Rejected, Some(&dead), &[], true),
        EffectiveVerdict::Stale {
            from: StoredVerdict::Rejected,
            reason: StaleReason::AssetGone,
        }
    );
}

#[test]
fn effective_hash_mismatch_or_missing_is_changed() {
    // 5 级：不符 / 任一 None（含双 None）都视为过期。
    let diff = evidence(true, true, Some("a"), Some("b"));
    let none_rec = evidence(true, true, None, Some("a"));
    let none_cur = evidence(true, true, Some("a"), None);
    let both_none = evidence(true, true, None, None);
    for ev in [diff, none_rec, none_cur, both_none] {
        assert_eq!(
            effective_status(StoredVerdict::Confirmed, Some(&ev), &[], true),
            EffectiveVerdict::Stale {
                from: StoredVerdict::Confirmed,
                reason: StaleReason::AssetChanged,
            }
        );
    }
}

#[test]
fn effective_healthy_evidence_stays() {
    let ok = evidence(true, true, Some("h"), Some("h"));
    assert_eq!(
        effective_status(StoredVerdict::Confirmed, Some(&ok), &[], true),
        EffectiveVerdict::Stored(StoredVerdict::Confirmed)
    );
}

#[test]
fn effective_anchors_first_hit_wins() {
    // 6 级：逐条取第一条命中；web / message 不参与失效链。
    let ok = evidence(true, true, Some("h"), Some("h"));
    let revoked = anchor(AnchorKind::SnapshotDoc, true, false, Some("h"), Some("h"));
    let source_gone = anchor(AnchorKind::Source, false, true, None, None);
    assert_eq!(
        effective_status(
            StoredVerdict::Confirmed,
            Some(&ok),
            &[revoked, source_gone],
            true
        ),
        EffectiveVerdict::Stale {
            from: StoredVerdict::Confirmed,
            reason: StaleReason::SnapshotRevoked,
        }
    );
    let web = anchor(AnchorKind::Web, false, false, None, None);
    let msg = anchor(AnchorKind::Message, false, false, None, None);
    assert_eq!(
        effective_status(StoredVerdict::Confirmed, Some(&ok), &[web, msg], true),
        EffectiveVerdict::Stored(StoredVerdict::Confirmed)
    );
}

#[test]
fn check_upgrade_withdraw_and_no_record() {
    // 撤回：有记录即通过；无记录 + unverified → NoRecord。
    assert_eq!(
        check_upgrade(
            Some(StoredVerdict::Confirmed),
            StoredVerdict::Unverified,
            None,
            None
        ),
        Ok(())
    );
    assert_eq!(
        check_upgrade(None, StoredVerdict::Unverified, None, None),
        Err(VerdictReject::NoRecord)
    );
}

#[test]
fn check_upgrade_semantic_guards() {
    // 同态 / 终态 / confirmed↔rejected 不可直改。
    assert_eq!(
        check_upgrade(
            Some(StoredVerdict::Confirmed),
            StoredVerdict::Confirmed,
            None,
            None
        ),
        Err(VerdictReject::SameState)
    );
    assert_eq!(
        check_upgrade(
            Some(StoredVerdict::Superseded),
            StoredVerdict::Confirmed,
            None,
            None
        ),
        Err(VerdictReject::Terminal)
    );
    assert_eq!(
        check_upgrade(
            Some(StoredVerdict::Confirmed),
            StoredVerdict::Rejected,
            None,
            None
        ),
        Err(VerdictReject::DirectFlip)
    );
    assert_eq!(
        check_upgrade(
            Some(StoredVerdict::Rejected),
            StoredVerdict::Confirmed,
            None,
            None
        ),
        Err(VerdictReject::DirectFlip)
    );
    // 取代：本卡须已有裁决；目标须存在且有裁决。
    assert_eq!(
        check_upgrade(
            Some(StoredVerdict::Unverified),
            StoredVerdict::Superseded,
            None,
            None
        ),
        Err(VerdictReject::CurrentNotVerdicted)
    );
    assert_eq!(
        check_upgrade(
            Some(StoredVerdict::Confirmed),
            StoredVerdict::Superseded,
            None,
            None
        ),
        Err(VerdictReject::SupersedeTargetMissing)
    );
    let missing = SupersedeFacts {
        target_found: false,
        target_has_verdict: false,
    };
    assert_eq!(
        check_upgrade(
            Some(StoredVerdict::Confirmed),
            StoredVerdict::Superseded,
            None,
            Some(&missing)
        ),
        Err(VerdictReject::SupersedeTargetMissing)
    );
    let no_verdict = SupersedeFacts {
        target_found: true,
        target_has_verdict: false,
    };
    assert_eq!(
        check_upgrade(
            Some(StoredVerdict::Confirmed),
            StoredVerdict::Superseded,
            None,
            Some(&no_verdict)
        ),
        Err(VerdictReject::SupersedeTargetUnverdicted)
    );
    let ok_sup = SupersedeFacts {
        target_found: true,
        target_has_verdict: true,
    };
    assert_eq!(
        check_upgrade(
            Some(StoredVerdict::Confirmed),
            StoredVerdict::Superseded,
            None,
            Some(&ok_sup)
        ),
        Ok(())
    );
}

#[test]
fn check_upgrade_evidence_rules() {
    // 缺证据拒升（confirmed / rejected 都要证据）。
    assert_eq!(
        check_upgrade(None, StoredVerdict::Confirmed, None, None),
        Err(VerdictReject::EvidenceMissing)
    );
    assert_eq!(
        check_upgrade(None, StoredVerdict::Rejected, None, None),
        Err(VerdictReject::EvidenceMissing)
    );
    // scratch / 墓碑（不活）拒升；资产行不在拒升。
    let dead = evidence(true, false, Some("h"), Some("h"));
    assert_eq!(
        check_upgrade(None, StoredVerdict::Confirmed, Some(&dead), None),
        Err(VerdictReject::EvidenceNotLive)
    );
    let gone = evidence(false, false, None, None);
    assert_eq!(
        check_upgrade(None, StoredVerdict::Confirmed, Some(&gone), None),
        Err(VerdictReject::EvidenceNotLive)
    );
    // hash 未冻结拒升。
    let no_hash = evidence(true, true, None, None);
    assert_eq!(
        check_upgrade(None, StoredVerdict::Confirmed, Some(&no_hash), None),
        Err(VerdictReject::EvidenceNoHash)
    );
    // 健康证据放行；撤回不要求证据。
    let ok = evidence(true, true, Some("h"), Some("h"));
    assert_eq!(
        check_upgrade(None, StoredVerdict::Confirmed, Some(&ok), None),
        Ok(())
    );
    assert_eq!(
        check_upgrade(
            Some(StoredVerdict::Confirmed),
            StoredVerdict::Unverified,
            Some(&no_hash),
            None
        ),
        Ok(())
    );
}
