//! K02：通过真实 Store 和裁决门面区分冻结、活源及证据。
use super::*;
use crate::state::{KnSourceRow, KnVerdictRow};
use serde_json::{json, Value};

struct Case {
    store: Store,
    dir: crate::testkit::TempDir,
    source: KnSourceRow,
    snap: String,
    evidence: String,
}

impl Case {
    fn new() -> Self {
        let (dir, store, spec) = setup();
        let source = store
            .create_kn_source("default", &spec, "same", None, "中A")
            .unwrap();
        let snap = store
            .lock_knowledge_snapshot("default", &spec, "tester", None, false)
            .unwrap()
            .id;
        let path = dir.join("evidence.txt");
        std::fs::write(&path, "verified").unwrap();
        let evidence = crate::assets::register(
            &store,
            "default",
            None,
            path.to_str().unwrap(),
            None,
            None,
            true,
        )
        .unwrap()
        .id;
        Self {
            store,
            dir,
            source,
            snap,
            evidence,
        }
    }
    fn citation(&self, kind: &str) -> Value {
        json!({"kind":kind,"refId":self.source.id,"docHash":self.source.content_hash,"quoteText":"中","quoteOffset":0})
    }
    fn add(&self, item: Value) -> anyhow::Result<String> {
        Ok(add_card(
            &self.store,
            &self.snap,
            "A",
            "body",
            "finalized",
            Some(&json!({"anchors":[item]})),
        )?
        .id)
    }
    fn confirm(&self, item: Value) -> String {
        let id = self.add(item).unwrap();
        decide_verdict(
            &self.store,
            &id,
            "confirmed",
            Some(&self.evidence),
            None,
            None,
        )
        .unwrap();
        id
    }
    fn verdict(&self, id: &str) -> (KnVerdictRow, EffectiveVerdict) {
        list_verdicts(&self.store, "default", None)
            .unwrap()
            .into_iter()
            .find(|(v, _)| v.card_id == id)
            .unwrap()
    }
}

fn stale(reason: StaleReason) -> EffectiveVerdict {
    EffectiveVerdict::Stale {
        from: StoredVerdict::Confirmed,
        reason,
    }
}

#[test]
fn repeated_exact_quote_has_one_verified_origin() {
    let f = Case::new();
    let item = f.citation("source");
    let value = json!({"source":"same","seq":1,"anchors":[item,item]});

    let card = add_card(&f.store, &f.snap, "A", "body", "draft", Some(&value)).unwrap();
    let rows = f.store.list_kn_provenance(&card.id).unwrap();

    assert_eq!(card.provenance, Some(value), "保留原始展示字段");
    assert_eq!(rows.len(), 1, "同一引用应去重");
    assert_eq!(rows[0].verify_mode, "exact");
    assert_eq!(rows[0].quote_offset, Some(0));
    assert!(rows[0].verified_at.is_some(), "逐字核验须有时间");
}

#[test]
fn byte_ranges_require_an_exact_nonempty_utf8_slice() {
    let f = Case::new();
    for (offset, text) in [
        (-1, "中"),
        (1, "A"),
        (0, "xx"),
        (3, "B"),
        (4, ""),
        (4, "A"),
        (i64::MAX, "A"),
    ] {
        let mut item = f.citation("source");
        item["quoteText"] = json!(text);
        item["quoteOffset"] = json!(offset);

        let err = f.add(item).unwrap_err();

        assert!(
            err.to_string().contains("无法核验"),
            "{offset} {text}: {err}"
        );
    }
    let mut end = f.citation("snapshot_doc");
    end["quoteText"] = json!("A");
    end["quoteOffset"] = json!(3);
    f.add(end).unwrap();
    assert_eq!(
        f.store.list_kn_cards(&f.snap).unwrap().len(),
        1,
        "仅尾字节有效"
    );
}

#[test]
fn identical_document_in_another_spec_is_not_an_anchor() {
    let f = Case::new();
    let other = f.store.create_spec("default", "other").unwrap();
    let src = f
        .store
        .create_kn_source("default", &other.id, "same", None, "中A")
        .unwrap();
    let mut item = f.citation("source");
    item["refId"] = json!(src.id);

    let err = f.add(item).unwrap_err();

    assert!(err.to_string().contains("无法核验"), "{err}");
    assert!(
        f.store.list_kn_cards(&f.snap).unwrap().is_empty(),
        "不能按名称或哈希误配"
    );
}

#[test]
fn second_insert_failure_rolls_back_the_card_and_first_origin() {
    let f = Case::new();
    f.store
        .conn()
        .execute_batch(
            "CREATE TEMP TRIGGER fail_origin BEFORE INSERT ON kn_provenance
        WHEN NEW.kind='snapshot_doc' BEGIN SELECT RAISE(ABORT,'origin fault'); END;",
        )
        .unwrap();
    let value = json!([f.citation("source"), f.citation("snapshot_doc")]);

    let err = add_card(&f.store, &f.snap, "A", "text", "draft", Some(&value)).unwrap_err();

    assert!(err.to_string().contains("origin fault"), "{err}");
    assert!(
        f.store.list_kn_cards(&f.snap).unwrap().is_empty(),
        "卡也应回滚"
    );
    assert!(
        f.store
            .list_kn_provenance_by_ref("source", &f.source.id)
            .unwrap()
            .is_empty(),
        "无孤立出处"
    );
}

#[test]
fn live_edit_only_invalidates_the_dependent_claim() {
    let f = Case::new();
    let live = f.confirm(f.citation("source"));
    let frozen = f.confirm(f.citation("snapshot_doc"));
    assert_eq!(
        f.verdict(&live).1,
        EffectiveVerdict::Stored(StoredVerdict::Confirmed)
    );

    f.store.update_kn_source(&f.source.id, "new").unwrap();

    assert_eq!(f.verdict(&live).1, stale(StaleReason::SourceChanged));
    assert_eq!(f.verdict(&live).0.status, "confirmed", "有效态不能回写");
    assert_eq!(
        f.verdict(&frozen).1,
        EffectiveVerdict::Stored(StoredVerdict::Confirmed)
    );
}

#[test]
fn revoking_snapshot_invalidates_frozen_quote() {
    let f = Case::new();
    let id = f.confirm(f.citation("snapshot_doc"));

    assert!(
        f.store.revoke_kn_snapshot(&f.snap, None).unwrap(),
        "撤销应命中 S1"
    );

    assert_eq!(f.verdict(&id).1, stale(StaleReason::SnapshotRevoked));
}

#[test]
fn changed_asset_bytes_invalidate_quote_even_before_ledger_refresh() {
    let f = Case::new();
    let path = f.dir.join("origin.txt");
    std::fs::write(&path, "quote").unwrap();
    let asset = crate::assets::register(
        &f.store,
        "default",
        None,
        path.to_str().unwrap(),
        None,
        None,
        true,
    )
    .unwrap();
    let id=f.confirm(json!({"kind":"asset","refId":asset.id,"docHash":asset.content_hash,"quoteOffset":0,"quoteText":"quote"}));
    assert_eq!(
        f.verdict(&id).1,
        EffectiveVerdict::Stored(StoredVerdict::Confirmed)
    );

    std::fs::write(&path, "other").unwrap();

    assert_eq!(f.verdict(&id).1, stale(StaleReason::AssetChanged));
}

#[test]
fn evidence_removal_takes_priority_over_changed_source() {
    let f = Case::new();
    let id = f.confirm(f.citation("source"));
    f.store.update_kn_source(&f.source.id, "new").unwrap();

    f.store.mark_asset_deleted(&f.evidence, 123).unwrap();

    assert_eq!(f.verdict(&id).1, stale(StaleReason::AssetGone));
}

#[test]
fn foreign_evidence_cannot_confirm_a_card() {
    let f = Case::new();
    let project = f.store.create_project("other", None).unwrap();
    let path = f.dir.join("foreign.txt");
    std::fs::write(&path, "foreign").unwrap();
    let asset = crate::assets::register(
        &f.store,
        &project.id,
        None,
        path.to_str().unwrap(),
        None,
        None,
        true,
    )
    .unwrap();
    let id = f.add(f.citation("source")).unwrap();

    let err = decide_verdict(&f.store, &id, "confirmed", Some(&asset.id), None, None).unwrap_err();

    assert!(err.to_string().contains("不属于该项目"), "{err}");
    assert!(
        f.store.get_kn_verdict(&id).unwrap().is_none(),
        "不得留下裁决"
    );
}
