//! 知识真值裁决门面测试（T5）：审计留痕、升态守卫、decided_by 恒为 user。

use super::super::*;
use super::{add_card, create_source, lock, setup};
use crate::state::{AssetInput, AssetRow, Store};

/// 裁决测试 fixture：源 + 锁定快照 + 一张 finalized 卡。
fn verdict_setup() -> (crate::testkit::TempDir, Store, String, String) {
    let (dir, store, spec) = setup();
    create_source(&store, "default", &spec, "a.md", None, "x").unwrap();
    let snap = lock(&store, "default", &spec, "tester", None, false).unwrap();
    let card = add_card(&store, &snap.id, "结论", "正文", "finalized", None).unwrap();
    (dir, store, spec, card.id)
}

/// 证据资产 fixture（create_asset 只收 scratch|artifact；origin CHECK 白名单含 manual）。
fn verdict_asset(store: &Store, state: &str) -> AssetRow {
    store
        .create_asset(AssetInput {
            project_id: "default",
            session_id: None,
            name: "exp.py",
            path: "/tmp/exp.py",
            kind: "code",
            purpose: Some("证据"),
            state,
            size: 10,
            content_hash: Some("sha256:abc"),
            origin: "manual",
        })
        .unwrap()
}

#[test]
fn verdict_decide_leaves_replayable_audit() {
    let (_dir, store, _spec, card) = verdict_setup();
    let asset = verdict_asset(&store, "artifact");
    decide_verdict(
        &store,
        &card,
        "confirmed",
        Some(&asset.id),
        None,
        Some("实验通过"),
    )
    .unwrap();
    let events = store
        .list_audit_events(&crate::state::AuditFilter {
            session_id: None,
            action: Some("knowledge.verdict"),
            query: None,
            limit: 10,
            offset: 0,
        })
        .unwrap();
    let ev = events
        .iter()
        .find(|e| e.action == "knowledge.verdict.decide")
        .expect("decide 审计应可查");
    // 审计即历史：detail 必须同时含 from 与 to。
    let detail = ev.detail.to_string();
    assert!(detail.contains("\"from\""), "{detail}");
    assert!(detail.contains("\"to\""), "{detail}");
}

#[test]
fn verdict_confirmed_requires_evidence() {
    let (_dir, store, _spec, card) = verdict_setup();
    let err = decide_verdict(&store, &card, "confirmed", None, None, None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("必须提供证据资产"), "{err}");
}

#[test]
fn verdict_scratch_asset_rejected() {
    let (_dir, store, _spec, card) = verdict_setup();
    let scratch = verdict_asset(&store, "scratch");
    let err = decide_verdict(&store, &card, "confirmed", Some(&scratch.id), None, None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("草稿态"), "{err}");
}

#[test]
fn verdict_no_direct_flip_but_withdraw_then_flip() {
    let (_dir, store, _spec, card) = verdict_setup();
    let asset = verdict_asset(&store, "artifact");
    decide_verdict(&store, &card, "confirmed", Some(&asset.id), None, None).unwrap();
    let err = decide_verdict(&store, &card, "rejected", Some(&asset.id), None, None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("不能直接改写"), "{err}");
    // 撤回后可再升。
    decide_verdict(&store, &card, "unverified", None, None, None).unwrap();
    decide_verdict(&store, &card, "rejected", Some(&asset.id), None, None).unwrap();
}

#[test]
fn verdict_supersede_target_needs_verdict_then_terminal() {
    let (_dir, store, _spec, card_a) = verdict_setup();
    let snap_id = store.get_kn_card(&card_a).unwrap().unwrap().snapshot_id;
    let card_b = add_card(&store, &snap_id, "目标卡", "正文", "finalized", None).unwrap();
    let asset = verdict_asset(&store, "artifact");
    decide_verdict(&store, &card_a, "confirmed", Some(&asset.id), None, None).unwrap();
    // 目标无裁决 → 拒。
    let err = decide_verdict(&store, &card_a, "superseded", None, Some(&card_b.id), None)
        .unwrap_err()
        .to_string();
    assert!(err.contains("尚未经裁决"), "{err}");
    // 目标确证后 A 可被取代；取代后是终态。
    decide_verdict(&store, &card_b.id, "confirmed", Some(&asset.id), None, None).unwrap();
    decide_verdict(&store, &card_a, "superseded", None, Some(&card_b.id), None).unwrap();
    let err2 = decide_verdict(&store, &card_a, "unverified", None, None, None)
        .unwrap_err()
        .to_string();
    assert!(err2.contains("终态"), "{err2}");
}

#[test]
fn verdict_decided_by_is_user_and_list_computes_effective() {
    let (_dir, store, spec, card) = verdict_setup();
    let asset = verdict_asset(&store, "artifact");
    decide_verdict(&store, &card, "confirmed", Some(&asset.id), None, None).unwrap();
    let row = store.get_kn_verdict(&card).unwrap().unwrap();
    assert_eq!(row.decided_by, "user", "D-3：内核固定写 user");
    let list = list_verdicts(&store, "default", Some(&spec)).unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(
        list[0].1,
        EffectiveVerdict::Stored(StoredVerdict::Confirmed)
    );
}
